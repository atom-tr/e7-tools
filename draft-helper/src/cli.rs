use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

use e7_common::app::{self, open_target};
use e7_common::capture::{CaptureMode, Capturer, Frame};
use e7_common::config::{self as common_config, ToolConfig};
use e7_common::say;
use e7_common::stop::StopFlag;

use crate::advisor::{first_pick, Advice, Advisor, Draft};
use crate::config::{data_dir, DraftConfig as Config};
use crate::heroes::Heroes;
use crate::model::Model;
use crate::vision::{DraftVision, Stage};

#[derive(Parser)]
#[command(
    name = "e7-draft-helper",
    version = e7_common::app_version!(),
    about = "Epic Seven: follow a World Arena draft on screen and suggest pre-bans, picks and the final ban. Never clicks."
)]
struct Cli {
    /// Config file (default: config.toml next to the executable).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Download hero list, hero pictures and recent World Arena matches of top players.
    UpdateData {
        /// Players whose last 100 matches are downloaded (default 1000, about 15 to 40 minutes).
        #[arg(long)]
        players: Option<u32>,
        /// Keep matches of the last N days (default 60).
        #[arg(long)]
        days: Option<u32>,
        /// Only refresh the hero list and pictures.
        #[arg(long)]
        art_only: bool,
    },
    /// Follow the draft on screen and print advice whenever it changes (default). Never clicks.
    Watch(ScreenArgs),
    /// Read the draft on screen (or --image) once and print advice.
    Read {
        #[command(flatten)]
        args: ScreenArgs,
        #[arg(long)]
        image: Option<PathBuf>,
    },
    /// Advice for a draft typed by hand, e.g. suggest --me "Frieren" --opp "Rinak,Amiki" --first
    Suggest {
        #[arg(long, default_value = "")]
        me: String,
        #[arg(long, default_value = "")]
        opp: String,
        #[arg(long, default_value = "")]
        prebans: String,
        /// You pick first.
        #[arg(long, conflicts_with = "second")]
        first: bool,
        /// You pick second.
        #[arg(long)]
        second: bool,
        /// Final ban advice (both teams have 5 heroes).
        #[arg(long)]
        ban: bool,
    },
    /// Show what the match data says: matches, model accuracy, most picked heroes.
    Stats,
    /// List visible windows, marking the ones recognized as Epic Seven/emulators.
    Windows {
        #[arg(long)]
        children: bool,
    },
    /// Show who made this tool.
    Credits,
}

#[derive(Args, Default, Clone)]
struct ScreenArgs {
    /// Exact window title of the game/emulator (default: auto-detect).
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    surface_class: Option<String>,
    #[arg(long, value_enum)]
    capture: Option<CaptureMode>,
}

impl ScreenArgs {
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
    }
}

pub struct Data {
    pub heroes: Heroes,
    pub model: Model,
}

impl Data {
    pub fn load(dir: &Path) -> Result<Self> {
        let heroes = Heroes::load(dir).unwrap_or_default();
        let matches = crate::matches::load(dir)?;
        Ok(Self { heroes, model: Model::train(&matches) })
    }
}

pub fn update_data(cfg: &Config, art_only: bool, stop: &StopFlag) -> Result<()> {
    let dir = data_dir();
    let heroes = Heroes::download(&dir)?;
    say!("Heroes: {}", heroes.heroes.len());
    crate::art::update(&dir, false)?;
    if !art_only {
        say!("Downloading recent World Arena matches of {} players (about 1 second per player)...", cfg.players);
        crate::matches::collect(&dir, cfg.players, cfg.days, stop)?;
    }
    Ok(())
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

pub fn print_advice(data: &Data, d: &Draft, advice: &Advice) {
    let names = |v: &[String]| v.iter().map(|c| data.heroes.name(c).to_string()).collect::<Vec<_>>().join(", ");
    say!("");
    if let Some(s) = d.stage {
        say!(
            "Stage: {s:?}{}",
            match d.first {
                Some(true) => ", you pick first",
                Some(false) => ", you pick second",
                None => "",
            }
        );
    }
    if !d.prebans.is_empty() {
        say!("Pre-bans: {}", names(&d.prebans));
    }
    if !d.me.is_empty() || !d.opp.is_empty() {
        say!("You: {}", names(&d.me));
        say!("Opponent: {}", names(&d.opp));
    }
    match advice.win {
        Some(w) => say!("{} (win chance now {:.0}%)", advice.title, w * 100.0),
        None => say!("{}", advice.title),
    }
    for r in &advice.rows {
        say!("  {:<28} {:>4.0}%  {}", r.name, r.win * 100.0, r.note);
    }
    for l in &advice.lines {
        say!("{l}");
    }
}

fn names_to_codes(heroes: &Heroes, list: &str) -> Result<Vec<String>> {
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|n| heroes.find(n).map(String::from).with_context(|| format!("unknown hero {n:?}")))
        .collect()
}

fn cmd_stats(data: &Data) {
    let m = &data.model;
    say!("Matches: {}, heroes with 20+ picks: {}", m.matches, m.codes.len());
    if m.matches == 0 {
        say!("No match data yet: run update-data.");
        return;
    }
    say!(
        "Model accuracy on held-out matches: {:.1}% (5 picks), {:.1}% (after bans)",
        m.accuracy[0] * 100.0,
        m.accuracy[1] * 100.0
    );
    say!("Win chance scale from held-out matches: {:.2} (5 picks), {:.2} (after bans)", m.scale[0], m.scale[1]);
    let mut by_pick: Vec<u16> = (0..m.codes.len() as u16).collect();
    by_pick.sort_by(|a, b| m.stats[*b as usize].picked.cmp(&m.stats[*a as usize].picked));
    say!("Most picked:");
    for h in by_pick.into_iter().take(20) {
        let s = &m.stats[h as usize];
        say!(
            "  {:<28} picked {:>4.1}%  banned {:>4.1}% of picks  win {:>4.1}%",
            data.heroes.name(&m.codes[h as usize]),
            m.pick_rate(h) * 100.0,
            s.banned as f32 / s.picked.max(1) as f32 * 100.0,
            m.win_rate(h) * 100.0
        );
    }
}

pub fn main() {
    app::console_main(|_launched_bare| {
        let version = e7_common::app_version!();
        let matches = Cli::command().long_version(e7_common::credit::long_version(version)).get_matches();
        let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
        e7_common::credit::print_run_line("e7-draft-helper", version);
        let config_path = cli.config.clone().unwrap_or_else(common_config::default_path);
        let mut cfg: Config = common_config::load(&config_path)?;
        match cli.command.unwrap_or(Command::Watch(ScreenArgs::default())) {
            Command::Credits => {
                println!("{}", e7_common::credit::block());
                Ok(())
            }
            Command::Windows { children } => {
                app::list_windows(children);
                Ok(())
            }
            Command::UpdateData { players, days, art_only } => {
                if let Some(v) = players {
                    cfg.players = v;
                }
                if let Some(v) = days {
                    cfg.days = v;
                }
                cfg.validate()?;
                app::run_with_stop_key(&cfg.stop_key.clone(), |stop| update_data(&cfg, art_only, stop))
            }
            Command::Stats => {
                cmd_stats(&Data::load(&data_dir())?);
                Ok(())
            }
            Command::Suggest { me, opp, prebans, first, second, ban } => {
                let data = Data::load(&data_dir())?;
                let d = Draft {
                    stage: Some(if ban { Stage::Ban } else { Stage::MyTurn }),
                    me: names_to_codes(&data.heroes, &me)?,
                    opp: names_to_codes(&data.heroes, &opp)?,
                    prebans: names_to_codes(&data.heroes, &prebans)?,
                    banned: [None, None],
                    first: if first {
                        Some(true)
                    } else if second {
                        Some(false)
                    } else {
                        None
                    },
                };
                let d = Draft { first: d.first.or_else(|| first_pick(d.me.len(), d.opp.len(), d.stage)), ..d };
                print_advice(&data, &d, &Advisor::new(&data.model, &data.heroes, &cfg.owned).advise(&d));
                Ok(())
            }
            Command::Read { args, image } => {
                args.apply(&mut cfg);
                cfg.validate()?;
                let data = Data::load(&data_dir())?;
                let vision = DraftVision::load(&data_dir())?;
                let frame = capture_frame(&cfg, image.as_deref())?;
                if cfg.debug {
                    let path = e7_common::config::debug_dir().join("draft.png");
                    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
                    frame.to_rgb().save(&path).with_context(|| format!("save {}", path.display()))?;
                    say!("Saved {}", path.display());
                }
                let Some(r) = vision.read(&frame, None) else {
                    say!("No World Arena draft on screen.");
                    return Ok(());
                };
                let mut t = crate::watch::Tracker::default();
                t.update(&r);
                t.update(&r);
                let d = t.draft();
                print_advice(&data, &d, &Advisor::new(&data.model, &data.heroes, &cfg.owned).advise(&d));
                Ok(())
            }
            Command::Watch(args) => {
                args.apply(&mut cfg);
                cfg.validate()?;
                let data = Data::load(&data_dir())?;
                let vision = DraftVision::load(&data_dir())?;
                say!("Following the draft; Ctrl+C to stop. Nothing is clicked.");
                let advisor = Advisor::new(&data.model, &data.heroes, &cfg.owned);
                let watcher = crate::watch::Watcher::start(cfg.clone(), vision);
                for event in watcher.events.iter() {
                    match event {
                        crate::watch::Event::Draft(d) => print_advice(&data, &d, &advisor.advise(&d)),
                        crate::watch::Event::Idle => say!("Waiting for a World Arena draft..."),
                        crate::watch::Event::Error(e) => say!("Watch: {e}"),
                        crate::watch::Event::GameRect(_) => {}
                    }
                }
                Ok(())
            }
        }
    });
}
