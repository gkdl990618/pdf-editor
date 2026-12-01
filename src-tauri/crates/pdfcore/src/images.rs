use crate::content::flate_stream;
use crate::util::name;
use anyhow::{anyhow, Result};
use image::{DynamicImage, GenericImageView, ImageReader};
use lopdf::{Dictionary, Document, ObjectId, Stream};
use std::io::Cursor;

pub struct Embedded {
    pub id: ObjectId,
    pub width: u32,
    pub height: u32,
}

fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 3 && b[0] == 0xFF && b[1] == 0xD8 && b[2] == 0xFF
}

/// Embed an image file (JPEG passthrough, everything else as Flate RGB + SMask).
/// `white_to_alpha`: make near-white pixels transparent (for signatures / seals).
pub fn embed_image_bytes(lo: &mut Document, bytes: &[u8], white_to_alpha: bool) -> Result<Embedded> {
    if is_jpeg(bytes) && !white_to_alpha {
        use image::ImageDecoder;
        let dec = image::codecs::jpeg::JpegDecoder::new(Cursor::new(bytes))?;
        let (w, h) = dec.dimensions();
        let ct = dec.color_type();
        let cs = match ct {
            image::ColorType::L8 => Some("DeviceGray"),
            image::ColorType::Rgb8 => Some("DeviceRGB"),
            _ => None,
        };
        if let Some(cs) = cs {
            let mut d = Dictionary::new();
            d.set("Type", name("XObject"));
            d.set("Subtype", name("Image"));
            d.set("Width", w as i64);
            d.set("Height", h as i64);
            d.set("ColorSpace", name(cs));
            d.set("BitsPerComponent", 8);
            d.set("Filter", name("DCTDecode"));
            let id = lo.add_object(Stream::new(d, bytes.to_vec()).with_compression(false));
            return Ok(Embedded { id, width: w, height: h });
        }
    }
    let img = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.decode().map_err(|e| anyhow!("이미지를 읽을 수 없음: {e}"))?;
    embed_dynamic(lo, &img, white_to_alpha)
}

pub fn embed_dynamic(lo: &mut Document, img: &DynamicImage, white_to_alpha: bool) -> Result<Embedded> {
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    let mut alpha = Vec::with_capacity((w * h) as usize);
    let mut has_alpha = false;
    for p in rgba.pixels() {
        let [r, g, b, mut a] = p.0;
        if white_to_alpha {
            let lum = (r as u32 + g as u32 + b as u32) / 3;
            if lum > 235 {
                a = 0;
            } else if lum > 200 {
                a = ((235 - lum) * 255 / 35).min(a as u32) as u8;
            }
        }
        if a < 255 {
            has_alpha = true;
        }
        rgb.extend_from_slice(&[r, g, b]);
        alpha.push(a);
    }
    let mut d = Dictionary::new();
    d.set("Type", name("XObject"));
    d.set("Subtype", name("Image"));
    d.set("Width", w as i64);
    d.set("Height", h as i64);
    d.set("ColorSpace", name("DeviceRGB"));
    d.set("BitsPerComponent", 8);
    if has_alpha {
        let mut sd = Dictionary::new();
        sd.set("Type", name("XObject"));
        sd.set("Subtype", name("Image"));
        sd.set("Width", w as i64);
        sd.set("Height", h as i64);
        sd.set("ColorSpace", name("DeviceGray"));
        sd.set("BitsPerComponent", 8);
        let sid = lo.add_object(flate_stream(sd, &alpha));
        d.set("SMask", sid);
    }
    let id = lo.add_object(flate_stream(d, &rgb));
    Ok(Embedded { id, width: w, height: h })
}

pub fn embed_image_file(lo: &mut Document, path: &std::path::Path, white_to_alpha: bool) -> Result<Embedded> {
    let bytes = std::fs::read(path).map_err(|e| anyhow!("이미지 파일을 읽을 수 없음: {e}"))?;
    embed_image_bytes(lo, &bytes, white_to_alpha)
}

/// Pixel size of an image file without decoding everything.
pub fn image_size(bytes: &[u8]) -> Result<(u32, u32)> {
    Ok(ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_dimensions()?)
}

pub fn image_object_size(lo: &Document, id: ObjectId) -> Option<(f32, f32)> {
    let d = crate::util::get_dict(lo, id).ok()?;
    Some((d.get(b"Width").ok()?.as_float().ok()?, d.get(b"Height").ok()?.as_float().ok()?))
}


/// Encode an embedded image XObject back to a file: JPEG passthrough, otherwise PNG (with SMask alpha).
pub fn export_image(lo: &Document, id: ObjectId) -> Result<(Vec<u8>, &'static str)> {
    let s = lo.get_object(id).and_then(|o| o.as_stream()).map_err(|_| anyhow!("이미지를 찾을 수 없음"))?;
    let d = &s.dict;
    let filters = s.filters().unwrap_or_default();
    if filters == [b"DCTDecode".as_slice()] {
        return Ok((s.content.clone(), "jpg"));
    }
    let w = d.get(b"Width").and_then(|o| o.as_i64()).map_err(|_| anyhow!("이미지 크기 정보가 없음"))? as u32;
    let h = d.get(b"Height").and_then(|o| o.as_i64()).map_err(|_| anyhow!("이미지 크기 정보가 없음"))? as u32;
    let raw = s.decompressed_content().map_err(|_| anyhow!("이미지 압축을 풀 수 없음"))?;
    let gray = matches!(d.get(b"ColorSpace").ok().and_then(|o| o.as_name().ok()), Some(b"DeviceGray"));
    let n = (w * h) as usize;
    let mut rgba = image::RgbaImage::new(w, h);
    for i in 0..n {
        let px = if gray {
            let v = *raw.get(i).unwrap_or(&0);
            [v, v, v, 255]
        } else {
            [*raw.get(i * 3).unwrap_or(&0), *raw.get(i * 3 + 1).unwrap_or(&0), *raw.get(i * 3 + 2).unwrap_or(&0), 255]
        };
        rgba.put_pixel((i as u32) % w, (i as u32) / w, image::Rgba(px));
    }
    if let Ok(smask) = d.get(b"SMask").and_then(|o| o.as_reference()) {
        if let Ok(ms) = lo.get_object(smask).and_then(|o| o.as_stream()) {
            if let Ok(a) = ms.decompressed_content() {
                for (i, p) in rgba.pixels_mut().enumerate() {
                    p.0[3] = *a.get(i).unwrap_or(&255);
                }
            }
        }
    }
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(rgba).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)?;
    Ok((out, "png"))
}
