use std::io::{Read, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};
use e7_common::capture::Frame;
use image::{imageops, GrayImage, RgbImage, Rgba32FImage};
use rayon::prelude::*;

pub const REF_W: f32 = 2000.0;
pub const REF_H: f32 = 1070.0;
pub const S: f32 = 0.4;
pub const CANON_H: u32 = 428;

const CARD_TOP: [f32; 5] = [180.0, 328.0, 477.0, 625.0, 774.0];
const ART_H: f32 = 126.0;
const ART_LEFT: f32 = 27.0;
const ART_RIGHT: f32 = 1550.0;
pub const GUARD: usize = 2;
const PATCHES: [(Side, bool, [f32; 4]); 4] = [
    (Side::Me, false, [60.0, 190.0, 14.0, 90.0]),
    (Side::Me, true, [100.0, 188.0, 11.0, 79.0]),
    (Side::Opp, false, [1390.0, 1520.0, 14.0, 90.0]),
    (Side::Opp, true, [1372.0, 1474.0, 11.0, 79.0]),
];
const PREBAN_X: [f32; 4] = [649.0, 732.0, 842.0, 925.0];
const PREBAN_Y: f32 = 1008.0;
const PREBAN_D: f32 = 75.0;
const PREBAN_R: f32 = 27.0;
const LABEL_BOX: [f32; 4] = [660.0, 915.0, 30.0, 84.0];

const HERO_MIN: f32 = 0.80;
const HERO_GAP: f32 = 0.05;
const PREBAN_MIN: f32 = 0.80;
const PREBAN_GAP: f32 = 0.08;
const DIM_MIN: f32 = 0.50;
const LABEL_MIN: f32 = 0.75;
const GAIN_LOCKED: f32 = 0.76;
const GAIN_HELD: f32 = 0.36;
const REACH: i32 = 2;
const MAGIC: &[u8; 5] = b"E7DT1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Me,
    Opp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    MyTurn,
    OppTurn,
    Ban,
    Ready,
}

pub const STAGES: [(Stage, &str, &[u8]); 4] = [
    (Stage::MyTurn, "my_turn", include_bytes!("../assets/labels/my_turn.png")),
    (Stage::OppTurn, "opp_turn", include_bytes!("../assets/labels/opp_turn.png")),
    (Stage::Ban, "ban", include_bytes!("../assets/labels/ban.png")),
    (Stage::Ready, "ready", include_bytes!("../assets/labels/ready.png")),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardState {
    Empty,
    Held,
    Locked,
    Dark,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub hero: Option<String>,
    pub guess: String,
    pub state: CardState,
    pub score: f32,
    pub gap: f32,
    pub gain: f32,
    pub dimmed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftRead {
    pub stage: Stage,
    pub stage_score: f32,
    pub me: Vec<Card>,
    pub opp: Vec<Card>,
    pub prebans: Option<Vec<Option<String>>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub w: usize,
    pub h: usize,
    pub codes: Vec<String>,
    pub pixels: Vec<u8>,
    pub masks: Vec<u8>,
}

struct Matcher {
    w: usize,
    h: usize,
    codes: Vec<String>,
    tmpl: Vec<Vec<f32>>,
    mask: Vec<Vec<f32>>,
    n: Vec<f32>,
    norm2: Vec<f32>,
}

struct Match {
    code: String,
    score: f32,
    gap: f32,
    gain: f32,
    known: Option<(f32, f32)>,
}

impl Matcher {
    fn new(part: &Part) -> Self {
        let len = part.w * part.h;
        let mut m = Self {
            w: part.w,
            h: part.h,
            codes: part.codes.clone(),
            tmpl: vec![],
            mask: vec![],
            n: vec![],
            norm2: vec![],
        };
        for i in 0..part.codes.len() {
            let px = &part.pixels[i * len * 3..(i + 1) * len * 3];
            let mk = &part.masks[i * len..(i + 1) * len];
            let mask: Vec<f32> = (0..len * 3).map(|k| f32::from(mk[k / 3])).collect();
            let n: f32 = mask.iter().sum::<f32>().max(1.0);
            let mean = px.iter().zip(&mask).map(|(p, m)| f32::from(*p) * m).sum::<f32>() / n;
            let t: Vec<f32> = px.iter().zip(&mask).map(|(p, m)| (f32::from(*p) - mean) * m).collect();
            m.norm2.push(t.iter().map(|v| v * v).sum::<f32>().max(1e-6));
            m.n.push(n);
            m.tmpl.push(t);
            m.mask.push(mask);
        }
        m
    }

    fn match_at(&self, canon: &Canon, cx: f32, cy: f32, known: Option<&str>) -> Option<Match> {
        if self.codes.is_empty() {
            return None;
        }
        let queries: Vec<Vec<f32>> = (-REACH..=REACH)
            .flat_map(|dy| (-REACH..=REACH).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| canon.patch(cx + dx as f32, cy + dy as f32, self.w, self.h))
            .collect();
        let scored: Vec<(f32, f32)> = (0..self.codes.len())
            .into_par_iter()
            .map(|j| {
                let (t, m) = (&self.tmpl[j], &self.mask[j]);
                let mut best = (f32::MIN, 0.0);
                for q in &queries {
                    let (mut num, mut mq, mut mqq) = (0.0f32, 0.0f32, 0.0f32);
                    for k in 0..q.len() {
                        let v = q[k];
                        num += t[k] * v;
                        mq += m[k] * v;
                        mqq += m[k] * v * v;
                    }
                    let var = mqq - mq * mq / self.n[j];
                    let score = num / (self.norm2[j] * var.max(self.n[j])).sqrt();
                    if score > best.0 {
                        best = (score, num / self.norm2[j]);
                    }
                }
                best
            })
            .collect();
        let i = (0..scored.len()).max_by(|a, b| scored[*a].0.total_cmp(&scored[*b].0))?;
        let other =
            (0..scored.len()).filter(|j| self.codes[*j] != self.codes[i]).map(|j| scored[j].0).fold(f32::MIN, f32::max);
        let known = known.and_then(|k| {
            (0..scored.len()).filter(|j| self.codes[*j] == k).max_by(|a, b| scored[*a].0.total_cmp(&scored[*b].0))
        });
        Some(Match {
            code: self.codes[i].clone(),
            score: scored[i].0,
            gap: scored[i].0 - other,
            gain: scored[i].1,
            known: known.map(|k| scored[k]),
        })
    }
}

pub struct Canon {
    w: usize,
    h: usize,
    rgb: Vec<f32>,
    gray: GrayImage,
}

impl Canon {
    pub fn new(img: &RgbImage) -> Option<Self> {
        let (w, h) = img.dimensions();
        if h < 300 || (w as f32) / (h as f32) < 1.76 {
            return None;
        }
        let cw = ((w as f32) * CANON_H as f32 / h as f32).round() as u32;
        let small = imageops::resize(img, cw, CANON_H, imageops::FilterType::Triangle);
        let gray = image::DynamicImage::ImageRgb8(small.clone()).to_luma8();
        Some(Self {
            w: cw as usize,
            h: CANON_H as usize,
            rgb: small.into_raw().into_iter().map(f32::from).collect(),
            gray,
        })
    }

    fn x(&self, x: f32, side: Option<Side>) -> f32 {
        match side {
            Some(Side::Me) => x * S,
            Some(Side::Opp) => self.w as f32 - (REF_W - x) * S,
            None => self.w as f32 / 2.0 + (x - REF_W / 2.0) * S,
        }
    }

    fn sample(&self, x: f32, y: f32, c: usize) -> f32 {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |xx: usize, yy: usize| self.rgb[(yy * self.w + xx) * 3 + c];
        let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
        let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    fn patch(&self, cx: f32, cy: f32, w: usize, h: usize) -> Vec<f32> {
        let (left, top) = (cx - w as f32 / 2.0, cy - h as f32 / 2.0);
        let mut out = Vec::with_capacity(w * h * 3);
        for v in 0..h {
            for u in 0..w {
                for c in 0..3 {
                    out.push(self.sample(left + u as f32, top + v as f32, c));
                }
            }
        }
        out
    }
}

pub struct Templates {
    pub cards: Vec<Part>,
    pub preban: Part,
}

pub fn patch_size(i: usize) -> (usize, usize) {
    let [x0, x1, y0, y1] = PATCHES[i].2;
    (((x1 - x0) * S).round() as usize, ((y1 - y0) * S).round() as usize)
}

pub fn preban_side() -> usize {
    ((2.0 * PREBAN_R * S).round() as usize) | 1
}

fn premultiplied(img: &image::RgbaImage) -> Rgba32FImage {
    Rgba32FImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let a = f32::from(p[3]) / 255.0;
        image::Rgba([f32::from(p[0]) / 255.0 * a, f32::from(p[1]) / 255.0 * a, f32::from(p[2]) / 255.0 * a, a])
    })
}

fn sample_rgba(img: &Rgba32FImage, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |xx: i64, yy: i64| {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            [0.0; 4]
        } else {
            img.get_pixel(xx as u32, yy as u32).0
        }
    };
    let mut out = [0.0; 4];
    for (k, o) in out.iter_mut().enumerate() {
        let top = at(x0, y0)[k] * (1.0 - fx) + at(x0 + 1, y0)[k] * fx;
        let bottom = at(x0, y0 + 1)[k] * (1.0 - fx) + at(x0 + 1, y0 + 1)[k] * fx;
        *o = top * (1.0 - fy) + bottom * fy;
    }
    out
}

fn scaled(img: &image::RgbaImage, scale: f32, flip: bool) -> Rgba32FImage {
    let src = premultiplied(&if flip { imageops::flip_horizontal(img) } else { img.clone() });
    let w = ((img.width() as f32) * scale).round().max(1.0) as u32;
    let h = ((img.height() as f32) * scale).round().max(1.0) as u32;
    imageops::resize(&src, w, h, imageops::FilterType::Triangle)
}

fn push_pixel(part: &mut Part, p: [f32; 4], inside: bool) {
    let a = p[3];
    for c in &p[..3] {
        part.pixels.push((c / a.max(1e-3) * 255.0).round().clamp(0.0, 255.0) as u8);
    }
    part.masks.push(u8::from(inside && a > 0.9));
}

pub fn card_template(part: &mut Part, i: usize, code: &str, wide: &image::RgbaImage) -> bool {
    let (side, _, [x0, x1, y0, y1]) = PATCHES[i];
    let (w, h) = patch_size(i);
    let scale = ART_H * S / wide.height() as f32;
    let art = scaled(wide, scale, side == Side::Me);
    let left = match side {
        Side::Me => ART_LEFT * S,
        Side::Opp => ART_RIGHT * S - art.width() as f32,
    };
    let (px0, py0) = ((x0 + x1) / 2.0 * S - w as f32 / 2.0, (y0 + y1) / 2.0 * S - h as f32 / 2.0);
    let start = part.masks.len();
    for v in 0..h {
        for u in 0..w {
            let p = sample_rgba(&art, px0 + u as f32 - left, py0 + v as f32);
            push_pixel(part, p, true);
        }
    }
    let filled = part.masks[start..].iter().filter(|m| **m == 1).count();
    if (filled as f32) < 0.25 * (w * h) as f32 {
        part.masks.truncate(start);
        part.pixels.truncate(start * 3);
        return false;
    }
    part.w = w;
    part.h = h;
    part.codes.push(code.to_string());
    true
}

pub fn preban_template(part: &mut Part, code: &str, round: &image::RgbaImage) {
    let side = preban_side();
    let art = scaled(round, PREBAN_D * S / round.height() as f32, false);
    let (cx, cy) = (art.width() as f32 / 2.0, art.height() as f32 / 2.0);
    let r = PREBAN_R * S;
    let c = (side / 2) as f32;
    for v in 0..side {
        for u in 0..side {
            let (du, dv) = (u as f32 - c, v as f32 - c);
            let p = sample_rgba(&art, cx + du - 0.5, cy + dv - 0.5);
            push_pixel(part, p, du * du + dv * dv <= r * r);
        }
    }
    part.w = side;
    part.h = side;
    part.codes.push(code.to_string());
}

fn write_part(out: &mut Vec<u8>, p: &Part) {
    for v in [p.w, p.h, p.codes.len()] {
        out.extend_from_slice(&(v as u32).to_le_bytes());
    }
    for c in &p.codes {
        out.push(c.len() as u8);
        out.extend_from_slice(c.as_bytes());
    }
    out.extend_from_slice(&p.pixels);
    out.extend_from_slice(&p.masks);
}

fn read_part(data: &[u8], pos: &mut usize) -> Result<Part> {
    let mut take = |n: usize| -> Result<&[u8]> {
        let s = data.get(*pos..*pos + n).context("template file is cut short")?;
        *pos += n;
        Ok(s)
    };
    let mut nums = [0usize; 3];
    for v in &mut nums {
        *v = u32::from_le_bytes(take(4)?.try_into()?) as usize;
    }
    let [w, h, n] = nums;
    anyhow::ensure!(w * h > 0 && w * h < 100_000 && n < 10_000, "bad template sizes");
    let mut codes = Vec::with_capacity(n);
    for _ in 0..n {
        let len = take(1)?[0] as usize;
        codes.push(String::from_utf8(take(len)?.to_vec())?);
    }
    let pixels = take(n * w * h * 3)?.to_vec();
    let masks = take(n * w * h)?.to_vec();
    Ok(Part { w, h, codes, pixels, masks })
}

impl Templates {
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut raw = MAGIC.to_vec();
        for p in self.cards.iter().chain(std::iter::once(&self.preban)) {
            write_part(&mut raw, p);
        }
        let tmp = path.with_extension("tmp");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        gz.write_all(&raw)?;
        std::fs::write(&tmp, gz.finish()?).with_context(|| format!("write {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| format!("write {}", path.display()))?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let file = std::fs::read(path).with_context(|| format!("read {} (run update-data first)", path.display()))?;
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(file.as_slice()).read_to_end(&mut raw).context("unpack templates")?;
        if !raw.starts_with(MAGIC) {
            bail!("{} is not a template file", path.display());
        }
        let mut pos = MAGIC.len();
        let cards = (0..4).map(|_| read_part(&raw, &mut pos)).collect::<Result<Vec<_>>>()?;
        let preban = read_part(&raw, &mut pos)?;
        Ok(Self { cards, preban })
    }
}

pub struct DraftVision {
    cards: Vec<Matcher>,
    preban: Matcher,
    labels: Vec<(Stage, GrayImage)>,
}

impl DraftVision {
    pub fn new(t: &Templates) -> Result<Self> {
        let labels = STAGES
            .iter()
            .map(|(stage, _, png)| Ok((*stage, image::load_from_memory(png)?.to_luma8())))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { cards: t.cards.iter().map(Matcher::new).collect(), preban: Matcher::new(&t.preban), labels })
    }

    pub fn load(dir: &Path) -> Result<Self> {
        Self::new(&Templates::load(&dir.join(crate::art::TEMPLATES))?)
    }

    fn label(&self, canon: &Canon) -> (Option<Stage>, f32) {
        let x0 = canon.x(LABEL_BOX[0], None).round().max(0.0) as u32;
        let x1 = (canon.x(LABEL_BOX[1], None).round() as u32).min(canon.w as u32);
        let (y0, y1) = ((LABEL_BOX[2] * S).round() as u32, (LABEL_BOX[3] * S).round() as u32);
        let roi = imageops::crop_imm(&canon.gray, x0, y0, x1.saturating_sub(x0), y1 - y0).to_image();
        if roi.pixels().map(|p| p.0[0]).max().unwrap_or(0) < 60 {
            return (None, 0.0);
        }
        let mut best = (None, 0.0f32);
        for (stage, tmpl) in &self.labels {
            let s = ccoeff_normed_max(&roi, tmpl);
            if s > best.1 {
                best = (Some(*stage), s);
            }
        }
        if best.1 >= LABEL_MIN {
            best
        } else {
            (None, best.1)
        }
    }

    fn card(&self, canon: &Canon, side: Side, i: usize, known: Option<&str>) -> Card {
        let k = PATCHES.iter().position(|(s, g, _)| *s == side && *g == (i == GUARD)).unwrap_or(0);
        let [x0, x1, y0, y1] = PATCHES[k].2;
        let cx = canon.x((x0 + x1) / 2.0, Some(side));
        let cy = (CARD_TOP[i] + (y0 + y1) / 2.0) * S;
        let empty = Card {
            hero: None,
            guess: String::new(),
            state: CardState::Empty,
            score: 0.0,
            gap: 0.0,
            gain: 0.0,
            dimmed: false,
        };
        let Some(m) = self.cards[k].match_at(canon, cx, cy, known) else { return empty };
        let mut card = Card {
            guess: m.code.clone(),
            score: m.score,
            gap: m.gap,
            gain: m.gain,
            dimmed: m.known.is_some_and(|(s, g)| s >= DIM_MIN && g < GAIN_HELD),
            ..empty
        };
        if m.score >= HERO_MIN && m.gap >= HERO_GAP {
            card.hero = Some(m.code);
            card.state = if m.gain >= GAIN_LOCKED {
                CardState::Locked
            } else if m.gain >= GAIN_HELD {
                CardState::Held
            } else {
                CardState::Dark
            };
        }
        card
    }

    fn preban(&self, canon: &Canon, i: usize) -> Option<String> {
        let m = self.preban.match_at(canon, canon.x(PREBAN_X[i], None), PREBAN_Y * S, None)?;
        (m.score >= PREBAN_MIN && m.gap >= PREBAN_GAP && m.gain >= GAIN_LOCKED).then_some(m.code)
    }

    pub fn read_rgb(&self, img: &RgbImage, known: Option<&[Vec<Option<String>>; 2]>) -> Option<DraftRead> {
        let canon = Canon::new(img)?;
        let (stage, stage_score) = self.label(&canon);
        let stage = stage?;
        let known_at = |s: usize, i: usize| known.and_then(|k| k[s].get(i).cloned().flatten());
        let me = (0..5).map(|i| self.card(&canon, Side::Me, i, known_at(0, i).as_deref())).collect();
        let opp = (0..5).map(|i| self.card(&canon, Side::Opp, i, known_at(1, i).as_deref())).collect();
        let prebans =
            matches!(stage, Stage::MyTurn | Stage::OppTurn).then(|| (0..4).map(|i| self.preban(&canon, i)).collect());
        Some(DraftRead { stage, stage_score, me, opp, prebans })
    }

    pub fn read(&self, frame: &Frame, known: Option<&[Vec<Option<String>>; 2]>) -> Option<DraftRead> {
        self.read_rgb(&frame.to_rgb(), known)
    }
}

fn ccoeff_normed_max(img: &GrayImage, tmpl: &GrayImage) -> f32 {
    let (iw, ih) = img.dimensions();
    let (tw, th) = tmpl.dimensions();
    if tw > iw || th > ih {
        return 0.0;
    }
    let t: Vec<f32> = tmpl.pixels().map(|p| f32::from(p.0[0])).collect();
    let n = t.len() as f32;
    let tm = t.iter().sum::<f32>() / n;
    let t: Vec<f32> = t.iter().map(|v| v - tm).collect();
    let tn: f32 = t.iter().map(|v| v * v).sum();
    let mut best = 0.0f32;
    for oy in 0..=(ih - th) {
        for ox in 0..=(iw - tw) {
            let (mut sum, mut sq, mut num) = (0.0f32, 0.0f32, 0.0f32);
            for y in 0..th {
                for x in 0..tw {
                    let v = f32::from(img.get_pixel(ox + x, oy + y).0[0]);
                    sum += v;
                    sq += v * v;
                    num += t[(y * tw + x) as usize] * v;
                }
            }
            let var = sq - sum * sum / n;
            if var > 1e-3 && tn > 1e-3 {
                best = best.max(num / (var * tn).sqrt());
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_templates() -> Option<Templates> {
        let art = std::env::var("E7_HERO_ART").ok()?;
        let mut pics = Vec::new();
        for (dir, kind) in [("wide", crate::art::Kind::Wide), ("round", crate::art::Kind::Round)] {
            for e in std::fs::read_dir(format!("{art}/{dir}")).ok()? {
                let p = e.ok()?.path();
                let code = p.file_stem()?.to_str()?.to_string();
                pics.push((code, kind, image::open(&p).ok()?.to_rgba8()));
            }
        }
        pics.sort_by(|a, b| a.0.cmp(&b.0));
        Some(crate::art::build(&pics))
    }

    fn truth() -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string("tests/fixtures/match.json").unwrap()).unwrap()
    }

    #[test]
    fn reads_the_draft_screens() {
        let Some(t) = local_templates() else { return };
        let v = DraftVision::new(&t).unwrap();
        let truth = truth();
        let picks = |side: &str| -> Vec<String> {
            truth["picks"][side].as_array().unwrap().iter().map(|h| h.as_str().unwrap().to_string()).collect()
        };
        let (me, opp) = (picks("me"), picks("opp"));
        for (name, stage) in [
            ("04_pick", Stage::OppTurn),
            ("09_pick", Stage::OppTurn),
            ("16_stage", Stage::Ban),
            ("20_banned", Stage::Ready),
        ] {
            let img = image::open(format!("tests/fixtures/{name}.jpg")).unwrap().to_rgb8();
            let r = v.read_rgb(&img, None).unwrap();
            assert_eq!(r.stage, stage, "{name}");
            for (cards, want) in [(&r.me, &me), (&r.opp, &opp)] {
                for (c, h) in cards.iter().zip(want) {
                    if c.state == CardState::Locked {
                        assert_eq!(c.hero.as_ref(), Some(h), "{name}");
                    }
                }
            }
            if let Some(p) = r.prebans {
                let got: Vec<String> = p.into_iter().map(Option::unwrap).collect();
                let set = |v: &[String]| v.iter().cloned().collect::<std::collections::BTreeSet<_>>();
                let want = |s: &str| {
                    set(&truth["prebans"][s]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|h| h.as_str().unwrap().to_string())
                        .collect::<Vec<_>>())
                };
                assert_eq!((set(&got[..2]), set(&got[2..])), (want("me"), want("opp")), "{name}");
            }
        }
        let small = imageops::resize(
            &image::open("tests/fixtures/20_banned.jpg").unwrap().to_rgb8(),
            1224,
            689,
            imageops::FilterType::Triangle,
        );
        let r = v.read_rgb(&small, None).unwrap();
        assert_eq!(r.opp.iter().take(4).map(|c| c.hero.clone().unwrap()).collect::<Vec<_>>(), opp[..4].to_vec());
    }

    #[test]
    fn ignores_screens_that_are_not_a_draft() {
        let v = DraftVision::new(&Templates { cards: vec![Part::default(); 4], preban: Part::default() }).unwrap();
        assert!(v.read_rgb(&RgbImage::new(1224, 689), None).is_none());
        assert!(v.read_rgb(&RgbImage::from_pixel(900, 689, image::Rgb([90, 90, 90])), None).is_none());
    }

    #[test]
    fn templates_survive_a_save_and_load() {
        let mut part = Part::default();
        let img = image::RgbaImage::from_fn(112, 112, |x, y| image::Rgba([(x * 2) as u8, (y * 2) as u8, 90, 255]));
        preban_template(&mut part, "c1001", &img);
        let t = Templates { cards: vec![part.clone(); 4], preban: part };
        let path = std::env::temp_dir().join(format!("e7dt-{}.bin.gz", std::process::id()));
        t.save(&path).unwrap();
        let back = Templates::load(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.preban, t.preban);
        assert_eq!(back.cards[3], t.cards[3]);
    }
}
