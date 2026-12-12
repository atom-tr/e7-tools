use anyhow::{Context, Result};
use image::imageops::{self, FilterType};
use image::GrayImage;
use rayon::prelude::*;
use std::sync::OnceLock;

pub const REF_W: u32 = 1920;
pub const REF_H: u32 = 1080;
pub const WORK_W: u32 = 960;
pub const WORK_H: u32 = 540;
const COARSE_DIV: u32 = 2;

pub struct Template {
    pub work: GrayImage,
    work_c: Centered,
    coarse_c: Centered,
}

impl Template {
    pub fn new(img: &GrayImage) -> Self {
        let scale = |div: u32| {
            let w = (img.width() * WORK_W / REF_W / div).max(4);
            let h = (img.height() * WORK_H / REF_H / div).max(4);
            imageops::resize(img, w, h, FilterType::Triangle)
        };
        let (work, coarse) = (scale(1), scale(COARSE_DIV));
        Self { work_c: Centered::new(&work), coarse_c: Centered::new(&coarse), work }
    }

    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self> {
        let img = image::load_from_memory(bytes).context("decode template png")?.to_luma8();
        Ok(Self::new(&img))
    }
}

pub struct Scene {
    pub work: GrayImage,
    coarse: GrayImage,
    work_ii: OnceLock<Integral>,
    coarse_ii: OnceLock<Integral>,
}

impl Scene {
    pub fn new(gray: &GrayImage) -> Self {
        let work = if gray.width() == WORK_W && gray.height() == WORK_H {
            gray.clone()
        } else {
            imageops::resize(gray, WORK_W, WORK_H, FilterType::Triangle)
        };
        let coarse = imageops::resize(&work, WORK_W / COARSE_DIV, WORK_H / COARSE_DIV, FilterType::Triangle);
        Self::from_parts(work, coarse)
    }

    fn from_parts(work: GrayImage, coarse: GrayImage) -> Self {
        Self { work, coarse, work_ii: OnceLock::new(), coarse_ii: OnceLock::new() }
    }

    fn work_ii(&self) -> &Integral {
        self.work_ii.get_or_init(|| Integral::new(&self.work))
    }

    fn coarse_ii(&self) -> &Integral {
        self.coarse_ii.get_or_init(|| Integral::new(&self.coarse))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Match {
    pub x: u32,
    pub y: u32,
    pub score: f32,
}

impl Match {
    pub fn norm(&self) -> (f64, f64) {
        (self.x as f64 / WORK_W as f64, self.y as f64 / WORK_H as f64)
    }
}

struct Integral {
    w: usize,
    sum: Vec<f64>,
    sq: Vec<f64>,
}

impl Integral {
    fn new(img: &GrayImage) -> Self {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let stride = w + 1;
        let mut sum = vec![0f64; stride * (h + 1)];
        let mut sq = vec![0f64; stride * (h + 1)];
        let raw = img.as_raw();
        for y in 0..h {
            let (mut rs, mut rq) = (0f64, 0f64);
            for x in 0..w {
                let v = raw[y * w + x] as f64;
                rs += v;
                rq += v * v;
                sum[(y + 1) * stride + x + 1] = sum[y * stride + x + 1] + rs;
                sq[(y + 1) * stride + x + 1] = sq[y * stride + x + 1] + rq;
            }
        }
        Self { w: stride, sum, sq }
    }

    fn window(&self, x: usize, y: usize, tw: usize, th: usize) -> (f64, f64) {
        let s = self.w;
        let a = |t: &Vec<f64>| t[(y + th) * s + x + tw] - t[y * s + x + tw] - t[(y + th) * s + x] + t[y * s + x];
        (a(&self.sum), a(&self.sq))
    }
}

struct Centered {
    c: Vec<f32>,
    energy: f64,
    w: usize,
    h: usize,
}

impl Centered {
    fn new(tpl: &GrayImage) -> Self {
        let n = (tpl.width() * tpl.height()) as f64;
        let mean = tpl.as_raw().iter().map(|&v| v as f64).sum::<f64>() / n;
        let c: Vec<f32> = tpl.as_raw().iter().map(|&v| (v as f64 - mean) as f32).collect();
        let energy = c.iter().map(|&v| (v as f64) * (v as f64)).sum();
        Self { c, energy, w: tpl.width() as usize, h: tpl.height() as usize }
    }
}

fn score_at(img: &GrayImage, ii: &Integral, t: &Centered, x: usize, y: usize) -> f32 {
    let w = img.width() as usize;
    let raw = img.as_raw();
    let mut cross = 0f32;
    for ty in 0..t.h {
        let row = &raw[(y + ty) * w + x..(y + ty) * w + x + t.w];
        let trow = &t.c[ty * t.w..(ty + 1) * t.w];
        cross += row.iter().zip(trow).map(|(&a, &b)| a as f32 * b).sum::<f32>();
    }
    let n = (t.w * t.h) as f64;
    let (s, sq) = ii.window(x, y, t.w, t.h);
    let var = sq - s * s / n;
    let denom = (var * t.energy).sqrt();
    if denom < 1e-6 {
        0.0
    } else {
        (cross as f64 / denom) as f32
    }
}

fn response(img: &GrayImage, ii: &Integral, t: &Centered) -> (Vec<f32>, usize, usize) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if t.w > w || t.h > h {
        return (Vec::new(), 0, 0);
    }
    let (rw, rh) = (w - t.w + 1, h - t.h + 1);
    let mut out = vec![0f32; rw * rh];
    out.par_chunks_mut(rw).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            *v = score_at(img, ii, t, x, y);
        }
    });
    (out, rw, rh)
}

pub fn find_in_columns(scene: &Scene, tpl: &Template, threshold: f32, x0: u32, x1: u32) -> (Option<Match>, f32) {
    let x0 = x0.min(WORK_W) & !(COARSE_DIV - 1);
    let x1 = x1.clamp(x0, WORK_W);
    let sub = Scene::from_parts(
        imageops::crop_imm(&scene.work, x0, 0, x1 - x0, WORK_H).to_image(),
        imageops::crop_imm(&scene.coarse, x0 / COARSE_DIV, 0, (x1 - x0) / COARSE_DIV, WORK_H / COARSE_DIV).to_image(),
    );
    let (m, best) = find(&sub, tpl, threshold);
    (m.map(|m| Match { x: m.x + x0, ..m }), best)
}

pub fn brightness_ratio(scene: &Scene, tpl: &Template, m: &Match) -> f32 {
    let (tw, th) = (tpl.work.width(), tpl.work.height());
    let mut s = 0u64;
    for y in m.y..(m.y + th).min(WORK_H) {
        for x in m.x..(m.x + tw).min(WORK_W) {
            s += scene.work.get_pixel(x, y).0[0] as u64;
        }
    }
    let scene_mean = s as f32 / (tw * th).max(1) as f32;
    let tpl_mean = tpl.work.as_raw().iter().map(|&v| v as u64).sum::<u64>() as f32 / (tw * th).max(1) as f32;
    if tpl_mean < 1.0 {
        1.0
    } else {
        scene_mean / tpl_mean
    }
}

pub fn difference(a: &Scene, b: &Scene, x0: u32, x1: u32) -> f32 {
    let (w, h) = (a.coarse.width(), a.coarse.height());
    let (c0, c1) = ((x0 / COARSE_DIV).min(w), (x1 / COARSE_DIV).min(w));
    let (mut sum, mut n) = (0u64, 0u64);
    for y in 0..h {
        for x in c0..c1 {
            let d = a.coarse.get_pixel(x, y).0[0] as i32 - b.coarse.get_pixel(x, y).0[0] as i32;
            sum += d.unsigned_abs() as u64;
            n += 1;
        }
    }
    if n == 0 {
        0.0
    } else {
        sum as f32 / n as f32
    }
}

pub fn find(scene: &Scene, tpl: &Template, threshold: f32) -> (Option<Match>, f32) {
    let (map, rw, rh) = response(&scene.coarse, scene.coarse_ii(), &tpl.coarse_c);
    if map.is_empty() {
        return (None, 0.0);
    }
    let coarse_thr = threshold - 0.2;
    let mut cands: Vec<(usize, usize, f32)> = Vec::new();
    for y in 0..rh {
        for x in 0..rw {
            let v = map[y * rw + x];
            if v < coarse_thr {
                continue;
            }
            let mut is_max = true;
            'n: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if (dx, dy) == (0, 0) || nx < 0 || ny < 0 || nx >= rw as i32 || ny >= rh as i32 {
                        continue;
                    }
                    if map[ny as usize * rw + nx as usize] > v {
                        is_max = false;
                        break 'n;
                    }
                }
            }
            if is_max {
                cands.push((x, y, v));
            }
        }
    }
    cands.sort_by(|a, b| b.2.total_cmp(&a.2));
    cands.truncate(8);
    let coarse_best = map.iter().copied().fold(f32::MIN, f32::max);

    let img = &scene.work;
    let t = &tpl.work_c;
    let (tw, th) = (t.w, t.h);
    let (w, h) = (img.width() as usize, img.height() as usize);
    let ii = scene.work_ii();
    let r = COARSE_DIV as i32 + 1;
    let mut best: Option<Match> = None;
    for (cx, cy, _) in cands {
        for dy in -r..=r {
            for dx in -r..=r {
                let x = cx as i32 * COARSE_DIV as i32 + dx;
                let y = cy as i32 * COARSE_DIV as i32 + dy;
                if x < 0 || y < 0 || x as usize + tw > w || y as usize + th > h {
                    continue;
                }
                let s = score_at(img, ii, t, x as usize, y as usize);
                if best.is_none_or(|b| s > b.score) {
                    best = Some(Match { x: x as u32, y: y as u32, score: s });
                }
            }
        }
    }
    let best_score = best.map_or(coarse_best, |b| b.score);
    (best.filter(|m| m.score >= threshold), best_score)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32, seed: u32) -> GrayImage {
        let mut s = seed;
        GrayImage::from_fn(w, h, |_, _| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            image::Luma([(s >> 24) as u8])
        })
    }

    #[test]
    fn finds_pasted_template() {
        let mut work = GrayImage::from_fn(WORK_W, WORK_H, |x, y| image::Luma([((x / 7 + y / 5) % 200) as u8]));
        let patch_ref = imageops::resize(&noise(35, 28, 7), 140, 112, FilterType::Nearest);
        let tpl = Template::new(&patch_ref);
        imageops::replace(&mut work, &tpl.work, 300, 222);
        let scene = Scene::new(&work);
        let (m, score) = find(&scene, &tpl, 0.75);
        let m = m.unwrap_or_else(|| panic!("not found, best score {score}"));
        assert!((m.x as i32 - 300).abs() <= 1 && (m.y as i32 - 222).abs() <= 1, "{m:?}");
        assert!(m.score > 0.95);
    }

    #[test]
    fn rejects_absent_template() {
        let work = GrayImage::from_fn(WORK_W, WORK_H, |x, y| image::Luma([((x / 7 + y / 5) % 200) as u8]));
        let patch_ref = imageops::resize(&noise(35, 28, 9), 140, 112, FilterType::Nearest);
        let tpl = Template::new(&patch_ref);
        let (m, _) = find(&Scene::new(&work), &tpl, 0.75);
        assert!(m.is_none());
    }
}
