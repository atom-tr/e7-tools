use anyhow::{Context, Result};
use e7_common::capture::Frame;

use crate::parse::TextLine;

#[cfg(windows)]
pub fn read_lines(frame: &Frame) -> Result<Vec<TextLine>> {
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

    let max = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let rgb = frame.to_rgb();
    let scale = if rgb.width() < 1600 { 2.0 } else { 1.0 };
    let (mut w, mut h) = ((rgb.width() as f32 * scale) as u32, (rgb.height() as f32 * scale) as u32);
    if w.max(h) > max {
        let shrink = max as f32 / w.max(h) as f32;
        w = (w as f32 * shrink) as u32;
        h = (h as f32 * shrink) as u32;
    }
    let img = image::imageops::resize(&rgb, w, h, image::imageops::FilterType::CatmullRom);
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
        let factor = rgb.width() as f32 / w as f32;
        out.push(TextLine {
            text,
            x: x * factor,
            y: y * factor,
            width: (right - x) * factor,
            height: (bottom - y) * factor,
        });
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn read_lines(_frame: &Frame) -> Result<Vec<TextLine>> {
    anyhow::bail!("reading the screen needs Windows OCR; enter the stats by hand")
}
