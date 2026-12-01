use crate::doc::Doc;
use anyhow::{anyhow, Result};
use pdfium_render::prelude::*;

pub struct Rgba {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn rotation(deg: i32) -> PdfPageRenderRotation {
    match deg {
        90 => PdfPageRenderRotation::Degrees90,
        180 => PdfPageRenderRotation::Degrees180,
        270 => PdfPageRenderRotation::Degrees270,
        _ => PdfPageRenderRotation::None,
    }
}

/// Render a page in display orientation (page rotation + view rotation).
/// `scale` = pixels per PDF point.
pub fn render_rgba(doc: &Doc, page: usize, scale: f32, annots: bool) -> Result<Rgba> {
    doc.check_page(page)?;
    let g = doc.geom(page);
    let (w, h) = g.display_size();
    let max_px = 12000.0;
    let mut s = scale.max(0.01);
    if w * s > max_px || h * s > max_px {
        s = (max_px / w).min(max_px / h);
    }
    let px_w = ((w * s).round() as i32).max(1);
    let px_h = ((h * s).round() as i32).max(1);
    let p = doc.pdf().pages().get(page as i32).map_err(|e| anyhow!("페이지 로드 실패: {e:?}"))?;
    let cfg = PdfRenderConfig::new()
        .set_fixed_size(px_w, px_h)
        .rotate(rotation(doc.view_rot), false)
        .render_annotations(annots)
        .render_form_data(true)
        .set_clear_color(PdfColor::new(255, 255, 255, 255));
    let bmp = p.render_with_config(&cfg).map_err(|e| anyhow!("렌더링 실패: {e:?}"))?;
    let width = bmp.width() as u32;
    let height = bmp.height() as u32;
    let data = bmp.as_rgba_bytes();
    Ok(Rgba { data, width, height })
}

pub fn encode_png(img: &Rgba, fast: bool) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity((img.width * img.height) as usize);
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if fast {
            enc.set_compression(png::Compression::Fast);
            enc.set_filter(png::FilterType::Sub);
        }
        let mut w = enc.write_header()?;
        w.write_image_data(&img.data)?;
    }
    Ok(out)
}

/// Opaque RGB image without alpha (pages are always on white).
pub fn to_rgb_image(img: &Rgba) -> image::RgbImage {
    let mut rgb = Vec::with_capacity((img.width * img.height * 3) as usize);
    for px in img.data.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    image::RgbImage::from_raw(img.width, img.height, rgb).expect("rgb buffer")
}

pub fn render_png(doc: &Doc, page: usize, scale: f32, annots: bool) -> Result<Vec<u8>> {
    let img = render_rgba(doc, page, scale, annots)?;
    encode_png(&img, true)
}

/// Render a display-space region of a page at `dpi`.
pub fn render_region(doc: &Doc, page: usize, rect: [f32; 4], dpi: f32, annots: bool) -> Result<Rgba> {
    let scale = dpi / 72.0;
    let full = render_rgba(doc, page, scale, annots)?;
    let g = doc.geom(page);
    let (w, _h) = g.display_size();
    let s = full.width as f32 / w;
    let x0 = ((rect[0].min(rect[2]) * s).floor().max(0.0) as u32).min(full.width.saturating_sub(1));
    let y0 = ((rect[1].min(rect[3]) * s).floor().max(0.0) as u32).min(full.height.saturating_sub(1));
    let x1 = ((rect[0].max(rect[2]) * s).ceil() as u32).clamp(x0 + 1, full.width);
    let y1 = ((rect[1].max(rect[3]) * s).ceil() as u32).clamp(y0 + 1, full.height);
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut data = Vec::with_capacity((cw * ch * 4) as usize);
    for y in y0..y1 {
        let start = ((y * full.width + x0) * 4) as usize;
        data.extend_from_slice(&full.data[start..start + (cw * 4) as usize]);
    }
    Ok(Rgba { data, width: cw, height: ch })
}
