use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::capture::Capturer;
use crate::input::Input;
use crate::stop::StopFlag;

const IDLE_LIMIT: Duration = Duration::from_secs(60 * 60);

pub fn serve(dir: &Path, capturer: &mut Capturer, input: &Input, stop: &StopFlag) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    crate::say!("Serving commands from {} (idle limit {} min)", dir.display(), IDLE_LIMIT.as_secs() / 60);
    let mut last = Instant::now();
    while !stop.is_stopped() {
        if last.elapsed() > IDLE_LIMIT {
            crate::say!("Idle for too long, exiting.");
            break;
        }
        let Some((id, path)) = next_command(dir)? else {
            stop.sleep(Duration::from_millis(100));
            continue;
        };
        last = Instant::now();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        let line = text.trim();
        let (quit, result) = match line {
            "quit" => (true, Ok("bye".to_string())),
            _ => (false, run_one(dir, line, capturer, input, stop)),
        };
        let reply = match &result {
            Ok(s) => format!("ok {s}"),
            Err(e) => format!("error {e:#}"),
        };
        crate::say!("[{id}] {line} -> {reply}");
        let tmp = dir.join(format!("res-{id}.tmp"));
        std::fs::write(&tmp, &reply).with_context(|| format!("write {}", tmp.display()))?;
        std::fs::rename(&tmp, dir.join(format!("res-{id}.txt"))).context("publish reply")?;
        if quit {
            break;
        }
    }
    Ok(())
}

fn next_command(dir: &Path) -> Result<Option<(String, PathBuf)>> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if let Some(id) = name.strip_prefix("cmd-").and_then(|n| n.strip_suffix(".txt")) {
            found.push((id.to_string(), path.clone()));
        }
    }
    found.sort();
    Ok(found.into_iter().next())
}

fn num(parts: &[&str], i: usize) -> Result<f64> {
    let s = parts.get(i).with_context(|| format!("missing argument {i}"))?;
    s.parse::<f64>().with_context(|| format!("bad number {s:?}"))
}

fn run_one(dir: &Path, line: &str, capturer: &mut Capturer, input: &Input, stop: &StopFlag) -> Result<String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    match parts.first().copied() {
        Some("snap") => {
            let name = parts.get(1).copied().unwrap_or("snap");
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                bail!("snapshot name may only contain letters, digits, - and _");
            }
            let frame = capturer.capture()?;
            let path = dir.join(format!("{name}.png"));
            frame.to_rgb().save(&path).with_context(|| format!("save {}", path.display()))?;
            Ok(format!("{}x{} {:?} {}", frame.width, frame.height, capturer.effective_mode(), path.display()))
        }
        Some("click") => {
            let (x, y) = (num(&parts, 1)?, num(&parts, 2)?);
            anyhow::ensure!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y), "coordinates must be 0..1");
            input.click(x, y)?;
            Ok(format!("clicked {x:.4} {y:.4}"))
        }
        Some("drag") => {
            let from = (num(&parts, 1)?, num(&parts, 2)?);
            let to = (num(&parts, 3)?, num(&parts, 4)?);
            let ms = num(&parts, 5).unwrap_or(400.0).clamp(50.0, 5000.0);
            input.drag(from, to, Duration::from_millis(ms as u64))?;
            Ok("dragged".into())
        }
        Some("home") => {
            let reached = crate::screens::Screens::new()?.go_home(capturer, input, stop, 8)?;
            Ok(if reached { "in the lobby".into() } else { "lobby not reached".into() })
        }
        Some("esc") => {
            input.escape()?;
            Ok("escape".into())
        }
        Some(other) => bail!("unknown command {other:?}"),
        None => bail!("empty command"),
    }
}
