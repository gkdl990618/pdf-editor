//! PDF size reduction: image downsampling/recompression, cleanup, object streams.

use crate::util::*;
use anyhow::{anyhow, Result};
use image::{DynamicImage, GrayImage, RgbImage};
use lopdf::{Document, Object};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct CompressOpts {
    pub images: bool,
    /// longest image side in pixels after downsampling
    pub max_dim: u32,
    pub quality: u8,
    pub remove_metadata: bool,
    pub object_streams: bool,
}

impl Default for CompressOpts {
    fn default() -> Self {
        CompressOpts { images: true, max_dim: 2000, quality: 75, remove_metadata: false, object_streams: true }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct CompressResult {
    pub before: u64,
    pub after: u64,
    pub images: usize,
    pub path: String,
}

fn colorspace_comps(lo: &Document, cs: &Object) -> Option<u8> {
    match deref(lo, cs) {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.len() >= 2 && a[0].as_name().ok() == Some(b"ICCBased") => {
            let s = deref(lo, &a[1]).as_stream().ok()?;
            match s.dict.get(b"N").ok()?.as_i64().ok()? {
                1 => Some(1),
                3 => Some(3),
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn compress_document(lo: &mut Document, o: &CompressOpts) -> Result<usize> {
    let mut count = 0;
    if o.images {
        let ids: Vec<lopdf::ObjectId> = lo.objects.keys().copied().collect();
        for id in ids {
            let Some(Object::Stream(s)) = lo.objects.get(&id) else { continue };
            let d = &s.dict;
            if d.get(b"Subtype").ok().and_then(|x| x.as_name().ok()) != Some(b"Image") {
                continue;
            }
            if d.get(b"ImageMask").ok().and_then(|x| x.as_bool().ok()).unwrap_or(false) || d.has(b"Decode") || d.has(b"Mask") {
                continue;
            }
            if d.get(b"BitsPerComponent").ok().and_then(|x| x.as_i64().ok()) != Some(8) {
                continue;
            }
            let Some(comps) = d.get(b"ColorSpace").ok().and_then(|cs| colorspace_comps(lo, cs)) else { continue };
            let (Some(w), Some(h)) = (d.get(b"Width").ok().and_then(|x| x.as_i64().ok()), d.get(b"Height").ok().and_then(|x| x.as_i64().ok())) else { continue };
            let (w, h) = (w as u32, h as u32);
            if w < 64 || h < 64 {
                continue;
            }
            let filters = s.filters().unwrap_or_default();
            let img: Option<DynamicImage> = if filters == [b"DCTDecode".as_slice()] {
                image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).ok()
            } else if filters.is_empty() || filters == [b"FlateDecode".as_slice()] {
                let raw = s.decompressed_content().ok();
                raw.and_then(|r| {
                    if r.len() < (w * h * comps as u32) as usize {
                        return None;
                    }
                    let r = r[..(w * h * comps as u32) as usize].to_vec();
                    if comps == 3 {
                        RgbImage::from_raw(w, h, r).map(DynamicImage::ImageRgb8)
                    } else {
                        GrayImage::from_raw(w, h, r).map(DynamicImage::ImageLuma8)
                    }
                })
            } else {
                None
            };
            let Some(mut img) = img else { continue };
            let old_len = s.content.len();
            let longest = w.max(h);
            if longest > o.max_dim {
                let sc = o.max_dim as f32 / longest as f32;
                img = img.resize((w as f32 * sc).round().max(1.0) as u32, (h as f32 * sc).round().max(1.0) as u32, image::imageops::FilterType::Triangle);
            }
            let gray = matches!(img, DynamicImage::ImageLuma8(_));
            let mut out = Vec::new();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, o.quality.clamp(10, 100));
            let res = if gray { enc.encode_image(&img.to_luma8()) } else { enc.encode_image(&img.to_rgb8()) };
            if res.is_err() || out.len() as f32 > old_len as f32 * 0.95 {
                continue;
            }
            let (nw, nh) = (img.width(), img.height());
            if let Some(Object::Stream(s)) = lo.objects.get_mut(&id) {
                s.dict.set("Filter", name("DCTDecode"));
                s.dict.remove(b"DecodeParms");
                s.dict.set("Width", nw as i64);
                s.dict.set("Height", nh as i64);
                s.dict.set("ColorSpace", name(if gray { "DeviceGray" } else { "DeviceRGB" }));
                s.dict.set("BitsPerComponent", 8);
                // set_content also rewrites /Length (a stale length corrupts the stream)
                s.set_content(out);
                s.allows_compression = false;
                count += 1;
            }
        }
    }
    if o.remove_metadata {
        if let Ok(cat) = lo.catalog_mut() {
            cat.remove(b"Metadata");
            cat.remove(b"PieceInfo");
        }
        let pages: Vec<lopdf::ObjectId> = crate::doc::page_ids(lo).unwrap_or_default();
        for p in pages {
            if let Ok(d) = get_dict_mut(lo, p) {
                d.remove(b"Thumb");
                d.remove(b"PieceInfo");
                d.remove(b"Metadata");
            }
        }
    }
    lo.prune_objects();
    lo.compress();
    Ok(count)
}

pub fn save_compact(lo: &mut Document, object_streams: bool) -> Result<Vec<u8>> {
    crate::doc::set_producer(lo);
    let mut out = Vec::new();
    if object_streams {
        if lo.version.as_str() < "1.5" {
            lo.version = "1.5".into();
        }
        let opts = lopdf::SaveOptions::builder().use_object_streams(true).use_xref_streams(true).max_objects_per_stream(100).compression_level(9).build();
        lo.save_with_options(&mut out, opts).map_err(|e| anyhow!("저장 실패: {e}"))?;
    } else {
        lo.save_to(&mut out).map_err(|e| anyhow!("저장 실패: {e}"))?;
    }
    Ok(out)
}

pub fn compress_file(input: &std::path::Path, output: &std::path::Path, o: &CompressOpts) -> Result<CompressResult> {
    let before = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    let mut lo = crate::pages::load_external(input, None)?;
    let images = compress_document(&mut lo, o)?;
    let bytes = save_compact(&mut lo, o.object_streams)?;
    crate::doc::write_atomic(output, &bytes)?;
    Ok(CompressResult { before, after: bytes.len() as u64, images, path: output.to_string_lossy().into_owned() })
}
