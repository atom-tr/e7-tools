use crate::capture::Frame;

pub type Rect = (f64, f64, f64, f64);

pub fn rgb_at(frame: &Frame, (fx, fy): (f64, f64)) -> (i32, i32, i32) {
    let x = ((fx * frame.width as f64) as u32).min(frame.width.saturating_sub(1));
    let y = ((fy * frame.height as f64) as u32).min(frame.height.saturating_sub(1));
    let i = ((y * frame.width + x) * 4) as usize;
    (frame.bgra[i + 2] as i32, frame.bgra[i + 1] as i32, frame.bgra[i] as i32)
}

fn pixel_range(frame: &Frame, (x0, y0, x1, y1): Rect) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
    let (w, h) = (frame.width as f64, frame.height as f64);
    ((x0 * w) as u32..((x1 * w) as u32).min(frame.width), (y0 * h) as u32..((y1 * h) as u32).min(frame.height))
}

pub fn count(frame: &Frame, rect: Rect, pred: impl Fn(i32, i32, i32) -> bool) -> (u32, u32) {
    let (xs, ys) = pixel_range(frame, rect);
    let (mut n, mut total) = (0, 0);
    for y in ys {
        for x in xs.clone() {
            let i = ((y * frame.width + x) * 4) as usize;
            if pred(frame.bgra[i + 2] as i32, frame.bgra[i + 1] as i32, frame.bgra[i] as i32) {
                n += 1;
            }
            total += 1;
        }
    }
    (n, total)
}

pub fn density(frame: &Frame, rect: Rect, pred: impl Fn(i32, i32, i32) -> bool) -> f64 {
    let (n, total) = count(frame, rect, pred);
    if total == 0 {
        0.0
    } else {
        n as f64 / total as f64
    }
}

pub fn difference(a: &Frame, b: &Frame, rect: Rect) -> f64 {
    if a.width != b.width || a.height != b.height {
        return 255.0;
    }
    let (xs, ys) = pixel_range(a, rect);
    let (mut sum, mut n) = (0u64, 0u64);
    for y in ys.step_by(2) {
        for x in xs.clone().step_by(2) {
            let i = ((y * a.width + x) * 4) as usize;
            let ga = a.bgra[i] as i32 + a.bgra[i + 1] as i32 + a.bgra[i + 2] as i32;
            let gb = b.bgra[i] as i32 + b.bgra[i + 1] as i32 + b.bgra[i + 2] as i32;
            sum += ((ga - gb).unsigned_abs() / 3) as u64;
            n += 1;
        }
    }
    if n == 0 {
        0.0
    } else {
        sum as f64 / n as f64
    }
}

pub mod color {
    pub fn orange(r: i32, g: i32, b: i32) -> bool {
        r > 200 && (90..185).contains(&g) && b < 110 && r - g > 60
    }
    pub fn glow(r: i32, g: i32, b: i32) -> bool {
        r > 200 && g > 150 && b < 140 && r - b > 90
    }
    pub fn green(r: i32, g: i32, b: i32) -> bool {
        g > 150 && g - r > 40 && g - b > 40
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, rgb: (u8, u8, u8)) -> Frame {
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            bgra.extend_from_slice(&[rgb.2, rgb.1, rgb.0, 255]);
        }
        Frame { width: w, height: h, bgra }
    }

    #[test]
    fn counts_and_differences() {
        let a = solid(64, 36, (255, 140, 40));
        assert_eq!(density(&a, (0.0, 0.0, 1.0, 1.0), color::orange), 1.0);
        assert_eq!(rgb_at(&a, (0.5, 0.5)), (255, 140, 40));
        let b = solid(64, 36, (255, 140, 40));
        assert_eq!(difference(&a, &b, (0.0, 0.0, 1.0, 1.0)), 0.0);
        let c = solid(64, 36, (0, 0, 0));
        assert!(difference(&a, &c, (0.0, 0.0, 1.0, 1.0)) > 100.0);
    }
}
