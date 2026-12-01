//! OCR: recognise text on scanned pages with the Windows OCR engine and add it to the page as an
//! invisible text layer, so the page can be searched, selected and copied.

use crate::content::{add_form, add_page_xobject, content_ids, ensure_wrapped, set_contents, Content, Res};
use crate::doc::PageInfo;
use crate::fonts::{FontSet, TextStyle};
use crate::geom::PageGeom;
use crate::util::*;
use anyhow::Result;
use lopdf::{Dictionary, Document, Object, Stream};
use serde::Serialize;

/// A recognised word; `rect` is in display points of the page (top-left origin).
#[derive(Serialize, Clone, Debug)]
pub struct OcrWord {
    pub text: String,
    pub rect: [f32; 4],
}

/// Add the words as invisible text (render mode 3) in a form XObject placed on the page.
pub fn add_text_layer(lo: &mut Document, page: &PageInfo, gv: &PageGeom, gn: &PageGeom, words: &[OcrWord]) -> Result<usize> {
    if words.is_empty() {
        return Ok(0);
    }
    ensure_wrapped(lo, page.id)?;
    let mut fs = FontSet::new();
    let primary = fs.style_font(&TextStyle::default())?;
    let mut c = Content::new();
    let mut n = 0;
    for w in words {
        let text = w.text.trim();
        if text.is_empty() {
            continue;
        }
        // view display → user → upright frame of the page without view rotation
        let rd = gn.rect_to_display(gv.rect_to_user(w.rect));
        let (bw, bh) = (rd[2] - rd[0], rd[3] - rd[1]);
        if bw <= 0.5 || bh <= 0.5 {
            continue;
        }
        let size = bh * 0.88;
        c.q().cm(&gn.box_matrix(rd));
        c.op("BT 3 Tr");
        fs.show_fitted(&mut c, primary, text, size, 0.0, bh * 0.2, bw);
        c.op("ET");
        c.qq();
        n += 1;
    }
    let mut res = Res::default();
    res.fonts = fs.write_all(lo)?;
    let user_box = page.crop;
    let mut extra = Dictionary::new();
    extra.set("PEOcrInfo", Object::string_literal(format!("{n}")));
    let form = add_form(lo, user_box, &c, &res, None, Some(extra));
    let name = format!("PEocr_{}", &crate::util::new_id()[..8]);
    add_page_xobject(lo, page.id, &name, form)?;
    let mut sd = Dictionary::new();
    sd.set("PEOcr", Object::string_literal(name.clone()));
    let sid = lo.add_object(Stream::new(sd, format!("q /{name} Do Q\n").into_bytes()));
    let mut items = content_ids(lo, page.id)?;
    items.push(Object::Reference(sid));
    set_contents(lo, page.id, items)?;
    let _ = get_dict(lo, page.id)?;
    Ok(n)
}

#[cfg(any(windows, winprint_check))]
mod engine {
    use super::OcrWord;
    use anyhow::{anyhow, bail, Result};
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    fn init() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
    }

    fn engine_for(lang: &str) -> Result<OcrEngine> {
        if !lang.is_empty() && lang != "auto" {
            let l = Language::CreateLanguage(&HSTRING::from(lang)).map_err(|e| anyhow!("언어 설정 오류: {e}"))?;
            if OcrEngine::IsLanguageSupported(&l).unwrap_or(false) {
                return OcrEngine::TryCreateFromLanguage(&l).map_err(|e| anyhow!("OCR 엔진을 만들 수 없음: {e}"));
            }
            // "en" → an installed "en-US" recognizer, etc.
            let base = lang.split('-').next().unwrap_or(lang).to_lowercase();
            if let Ok(list) = OcrEngine::AvailableRecognizerLanguages() {
                let n = list.Size().unwrap_or(0);
                for i in 0..n {
                    let Ok(cand) = list.GetAt(i) else { continue };
                    let tag = cand.LanguageTag().map(|t| t.to_string().to_lowercase()).unwrap_or_default();
                    if tag == base || tag.starts_with(&format!("{base}-")) {
                        return OcrEngine::TryCreateFromLanguage(&cand).map_err(|e| anyhow!("OCR 엔진을 만들 수 없음: {e}"));
                    }
                }
            }
            bail!("이 PC에 '{lang}' OCR 언어가 설치되어 있지 않음. Windows 설정 > 시간 및 언어 > 언어에서 해당 언어의 '광학 문자 인식'을 설치하세요.");
        }
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| anyhow!("Windows OCR을 사용할 수 없음. Windows 설정 > 시간 및 언어 > 언어에서 한국어 또는 영어의 '광학 문자 인식'을 설치하세요."))
    }

    /// Largest image side the OCR engine accepts.
    pub fn max_dimension() -> u32 {
        init();
        OcrEngine::MaxImageDimension().unwrap_or(2600).max(1000)
    }

    /// Recognise an RGBA image. Word rects are returned in pixels.
    pub fn recognize(rgba: &[u8], w: u32, h: u32, lang: &str) -> Result<Vec<OcrWord>> {
        init();
        let engine = engine_for(lang)?;
        let mut bgra = rgba.to_vec();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        let writer = DataWriter::new()?;
        writer.WriteBytes(&bgra)?;
        let buffer = writer.DetachBuffer()?;
        let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32, BitmapAlphaMode::Premultiplied)?;
        let result = engine.RecognizeAsync(&bmp)?.join()?;
        let mut out = Vec::new();
        let lines = result.Lines()?;
        for i in 0..lines.Size()? {
            let words = lines.GetAt(i)?.Words()?;
            for j in 0..words.Size()? {
                let word = words.GetAt(j)?;
                let r = word.BoundingRect()?;
                out.push(OcrWord { text: word.Text()?.to_string(), rect: [r.X, r.Y, r.X + r.Width, r.Y + r.Height] });
            }
        }
        Ok(out)
    }
}

#[cfg(any(windows, winprint_check))]
pub use engine::{max_dimension, recognize};

#[cfg(not(any(windows, winprint_check)))]
pub fn max_dimension() -> u32 {
    2600
}

#[cfg(not(any(windows, winprint_check)))]
pub fn recognize(_rgba: &[u8], _w: u32, _h: u32, _lang: &str) -> Result<Vec<OcrWord>> {
    anyhow::bail!("OCR은 Windows에서만 사용할 수 있음")
}
