use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use e7_common::app::open_target;
use e7_common::capture::{Capturer, Frame};

use crate::config::GearConfig;
use crate::gear::Item;

const TICK: Duration = Duration::from_millis(700);
const GRID_W: u32 = 64;
const GRID_H: u32 = 36;
const CHANGED_CELLS: usize = 12;
const STEADY_CELLS: usize = 3;

pub enum Event {
    Item(Item, Vec<String>),
    Error(String),
}

pub struct Watcher {
    stop: Arc<AtomicBool>,
    pub events: Receiver<Event>,
}

impl Watcher {
    pub fn start(cfg: GearConfig) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::channel();
        let flag = stop.clone();
        std::thread::spawn(move || {
            let send = |e: Event| tx.send(e).is_ok();
            let mut capturer = match open_target(&cfg) {
                Ok((target, surface)) => Capturer::new(target.handle, surface, cfg.capture),
                Err(e) => {
                    send(Event::Error(format!("{e:#}")));
                    return;
                }
            };
            let mut previous: Option<Vec<u8>> = None;
            let mut read: Option<Vec<u8>> = None;
            let mut last_item: Option<Item> = None;
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(TICK);
                let frame = match capturer.capture() {
                    Ok(f) => f,
                    Err(e) => {
                        if !send(Event::Error(format!("{e:#}"))) {
                            return;
                        }
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                };
                let sig = signature(&frame);
                let steady = previous.as_ref().is_some_and(|p| differs(p, &sig) <= STEADY_CELLS);
                let fresh = read.as_ref().is_none_or(|r| differs(r, &sig) >= CHANGED_CELLS);
                previous = Some(sig.clone());
                if !steady || !fresh {
                    continue;
                }
                read = Some(sig);
                match crate::cli::read_item(&frame) {
                    Ok((item, notes, _)) if !item.subs.is_empty() && last_item.as_ref() != Some(&item) => {
                        last_item = Some(item.clone());
                        if !send(Event::Item(item, notes)) {
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        if !send(Event::Error(format!("{e:#}"))) {
                            return;
                        }
                    }
                }
            }
        });
        Self { stop, events }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn signature(frame: &Frame) -> Vec<u8> {
    let (w, h) = (frame.width.max(1), frame.height.max(1));
    let mut out = Vec::with_capacity((GRID_W * GRID_H) as usize);
    for gy in 0..GRID_H {
        for gx in 0..GRID_W {
            let (x0, x1) = (gx * w / GRID_W, ((gx + 1) * w / GRID_W).max(gx * w / GRID_W + 1));
            let (y0, y1) = (gy * h / GRID_H, ((gy + 1) * h / GRID_H).max(gy * h / GRID_H + 1));
            let (mut sum, mut n) = (0u64, 0u64);
            for y in (y0..y1.min(h)).step_by(2) {
                for x in (x0..x1.min(w)).step_by(2) {
                    let i = ((y * w + x) * 4) as usize;
                    if let Some(p) = frame.bgra.get(i..i + 3) {
                        sum += (p[0] as u64 + 2 * p[1] as u64 + p[2] as u64) / 4;
                        n += 1;
                    }
                }
            }
            out.push((sum / n.max(1)) as u8);
        }
    }
    out
}

pub fn differs(a: &[u8], b: &[u8]) -> usize {
    if a.len() != b.len() {
        return usize::MAX;
    }
    a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 12).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(v: u8) -> Frame {
        Frame { width: 128, height: 72, bgra: [v, v, v, 255].repeat(128 * 72) }
    }

    #[test]
    fn same_frame_has_no_changed_cells() {
        assert_eq!(differs(&signature(&flat(40)), &signature(&flat(40))), 0);
    }

    #[test]
    fn a_changed_panel_counts_as_changed() {
        let mut f = flat(40);
        for y in 10..60 {
            for x in 80..120 {
                let i = (y * 128 + x) * 4;
                f.bgra[i..i + 3].copy_from_slice(&[200, 200, 200]);
            }
        }
        assert!(differs(&signature(&flat(40)), &signature(&f)) >= CHANGED_CELLS);
    }
}
