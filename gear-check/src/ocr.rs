use anyhow::Result;
use e7_common::capture::Frame;
use image::RgbImage;

use crate::parse::{self, TextLine};

pub fn read_lines(frame: &Frame) -> Result<Vec<TextLine>> {
    let rgb = frame.to_rgb();
    let full = read_image(&rgb, if rgb.width() < 1600 { 2.0 } else { 1.0 }, 0.0, 0.0)?;
    let Some((x, y, w, h)) = parse::card_region(&full, rgb.width(), rgb.height()) else { return Ok(full) };
    let mut lines: Vec<TextLine> = full.into_iter().filter(|l| parse::inside(l, (x, y, w, h))).collect();
    for scale in [3.0, 1.5] {
        let card = image::imageops::crop_imm(&rgb, x, y, w, h).to_image();
        let extra = read_image(&card, scale, x as f32, y as f32)?;
        parse::merge_lines(&mut lines, extra);
    }
    if let Some((ix, iy, iw, ih)) = parse::icon_region(&lines) {
        let icon = image::imageops::crop_imm(&rgb, ix, iy, iw, ih).to_image();
        let extra = read_image(&icon, 4.0, ix as f32, iy as f32)?;
        parse::merge_lines(&mut lines, extra);
    }
    Ok(lines)
}

#[cfg(windows)]
fn read_image(rgb: &RgbImage, scale: f32, offset_x: f32, offset_y: f32) -> Result<Vec<TextLine>> {
    use anyhow::Context;
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    let english = Language::CreateLanguage(&HSTRING::from("en-US")).context("create language")?;
    let engine = if OcrEngine::IsLanguageSupported(&english).unwrap_or(false) {
        OcrEngine::TryCreateFromLanguage(&english)
    } else {
        OcrEngine::TryCreateFromUserProfileLanguages()
    }
    .context("Windows OCR is not available: add an English language pack in Windows Settings")?;

    let max = OcrEngine::MaxImageDimension().unwrap_or(2600) as f32;
    let mut scale = scale;
    let longest = rgb.width().max(rgb.height()) as f32;
    if longest * scale > max {
        scale = max / longest;
    }
    let (w, h) = (((rgb.width() as f32 * scale) as u32).max(1), ((rgb.height() as f32 * scale) as u32).max(1));
    let img = image::imageops::resize(rgb, w, h, image::imageops::FilterType::CatmullRom);
    let bgra: Vec<u8> = img.pixels().flat_map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect();

    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
        BitmapAlphaMode::Premultiplied,
    )?;
    let result = engine.RecognizeAsync(&bitmap)?.get().context("OCR failed")?;
    let factor = rgb.width() as f32 / w as f32;
    let mut out = Vec::new();
    for line in result.Lines()? {
        let text = line.Text()?.to_string();
        let rects: Vec<_> = line.Words()?.into_iter().filter_map(|w| w.BoundingRect().ok()).collect();
        if rects.is_empty() {
            continue;
        }
        let x = rects.iter().map(|r| r.X).fold(f32::MAX, f32::min);
        let y = rects.iter().map(|r| r.Y).fold(f32::MAX, f32::min);
        let right = rects.iter().map(|r| r.X + r.Width).fold(f32::MIN, f32::max);
        let bottom = rects.iter().map(|r| r.Y + r.Height).fold(f32::MIN, f32::max);
        out.push(TextLine {
            text,
            x: offset_x + x * factor,
            y: offset_y + y * factor,
            width: (right - x) * factor,
            height: (bottom - y) * factor,
        });
    }
    Ok(out)
}

#[cfg(not(windows))]
fn read_image(_rgb: &RgbImage, _scale: f32, _offset_x: f32, _offset_y: f32) -> Result<Vec<TextLine>> {
    anyhow::bail!("reading the screen needs Windows OCR; enter the stats by hand")
}
