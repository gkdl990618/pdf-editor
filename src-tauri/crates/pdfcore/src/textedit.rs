//! "기존 텍스트 수정": replace a line of the page's original text.
//!
//! PDFium finds and removes the text objects of the line in a one-page copy of the original
//! content and regenerates that content; the regenerated streams replace the page's original
//! streams (the editor's own objects, decorations and wrapper streams stay as they are), and the
//! new text is added as a normal text object in a matching font, size and colour.

use crate::doc::{Doc, PageInfo};
use crate::fonts::TextStyle;
use crate::geom::PageGeom;
use crate::objects::{self, ObjModel};
use crate::util::*;
use anyhow::{anyhow, bail, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize, Clone, Debug)]
pub struct TextLine {
    /// display rect
    pub rect: [f32; 4],
    pub text: String,
    pub style: TextStyle,
}

struct Run {
    /// user space: left, bottom, right, top
    r: [f32; 4],
    text: String,
    size: f32,
    color: [u8; 3],
    font: String,
    bold: bool,
    italic: bool,
}

fn runs(page: &PdfPage) -> Vec<(usize, Run)> {
    let mut out = Vec::new();
    for (i, obj) in page.objects().iter().enumerate() {
        let Some(t) = obj.as_text_object() else { continue };
        let text = t.text();
        if text.trim().is_empty() {
            continue;
        }
        let Ok(q) = obj.bounds() else { continue };
        let b = q.to_rect();
        let r = [b.left().value, b.bottom().value, b.right().value, b.top().value];
        if r[2] - r[0] <= 0.0 || r[3] - r[1] <= 0.0 {
            continue;
        }
        let color = obj.fill_color().map(|c| [c.red(), c.green(), c.blue()]).unwrap_or([0, 0, 0]);
        let f = t.font();
        let font = f.name();
        let low = font.to_lowercase();
        let heavy = matches!(f.weight(), Ok(PdfFontWeight::Weight600 | PdfFontWeight::Weight700Bold | PdfFontWeight::Weight800 | PdfFontWeight::Weight900)) || matches!(f.weight(), Ok(PdfFontWeight::Custom(w)) if w >= 600);
        let bold = heavy || low.contains("bold") || low.contains("black") || low.contains("heavy") || f.is_bold_reenforced();
        let italic = f.is_italic() || low.contains("italic") || low.contains("oblique");
        out.push((i, Run { r, text, size: t.scaled_font_size().value.max(1.0), color, font, bold, italic }));
    }
    out
}

struct LineAcc {
    r: [f32; 4],
    parts: Vec<(f32, String)>,
    first: usize,
    members: Vec<usize>,
}

fn group_lines(rs: &[(usize, Run)]) -> Vec<LineAcc> {
    // 1. rows: runs that overlap vertically, top to bottom
    let mut idx: Vec<usize> = (0..rs.len()).collect();
    let cy = |k: usize| (rs[k].1.r[1] + rs[k].1.r[3]) / 2.0;
    idx.sort_by(|&a, &b| cy(b).partial_cmp(&cy(a)).unwrap_or(std::cmp::Ordering::Equal));
    let mut rows: Vec<(f32, f32, Vec<usize>)> = Vec::new();
    for k in idx {
        let r = rs[k].1.r;
        let h = r[3] - r[1];
        let n = rows.len();
        let hit = rows.iter_mut().skip(n.saturating_sub(4)).find(|row| {
            let ov = r[3].min(row.1) - r[1].max(row.0);
            ov > 0.5 * h.min(row.1 - row.0)
        });
        match hit {
            Some(row) => {
                row.0 = row.0.min(r[1]);
                row.1 = row.1.max(r[3]);
                row.2.push(k);
            }
            None => rows.push((r[1], r[3], vec![k])),
        }
    }
    // 2. split each row into lines at wide horizontal gaps (columns, tab stops)
    let mut lines: Vec<LineAcc> = Vec::new();
    for (_, _, mut ks) in rows {
        ks.sort_by(|&a, &b| rs[a].1.r[0].partial_cmp(&rs[b].1.r[0]).unwrap_or(std::cmp::Ordering::Equal));
        let mut cur: Option<LineAcc> = None;
        for k in ks {
            let run = &rs[k].1;
            match cur.as_mut() {
                Some(l) if run.r[0] - l.r[2] < run.size * 3.0 => {
                    l.r = [l.r[0].min(run.r[0]), l.r[1].min(run.r[1]), l.r[2].max(run.r[2]), l.r[3].max(run.r[3])];
                    l.parts.push((run.r[0], run.text.clone()));
                    l.members.push(k);
                }
                _ => {
                    if let Some(l) = cur.take() {
                        lines.push(l);
                    }
                    cur = Some(LineAcc { r: run.r, parts: vec![(run.r[0], run.text.clone())], first: k, members: vec![k] });
                }
            }
        }
        if let Some(l) = cur {
            lines.push(l);
        }
    }
    lines
}

fn line_text(rs: &[(usize, Run)], l: &LineAcc) -> String {
    let mut ms: Vec<usize> = l.members.clone();
    ms.sort_by(|&a, &b| rs[a].1.r[0].partial_cmp(&rs[b].1.r[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut s = String::new();
    let mut last_right: Option<f32> = None;
    for m in ms {
        let run = &rs[m].1;
        if let Some(lr) = last_right {
            if run.r[0] - lr > run.size * 0.2 && !s.ends_with(' ') && !run.text.starts_with(' ') {
                s.push(' ');
            }
        }
        s.push_str(&run.text);
        last_right = Some(run.r[2]);
    }
    s.trim_end().replace(['\r', '\n'], " ")
}

fn style_of(run: &Run) -> TextStyle {
    TextStyle {
        family: crate::fonts::match_family(&run.font),
        size: (run.size * 10.0).round() / 10.0,
        bold: run.bold,
        italic: run.italic,
        color: format!("#{:02X}{:02X}{:02X}", run.color[0], run.color[1], run.color[2]),
        ..Default::default()
    }
}

/// Editable lines of the page's own text (text inside forms and our objects is not included).
pub fn page_lines(doc: &Doc, page: usize) -> Result<Vec<TextLine>> {
    let pg = doc.pdf().pages().get(page as i32).map_err(|e| anyhow!("페이지를 열 수 없음: {e:?}"))?;
    let rs = runs(&pg);
    let gv = doc.geom(page);
    Ok(group_lines(&rs)
        .iter()
        .map(|l| {
            // style of the line's first word
            let lead = l.members.iter().map(|&k| &rs[k].1).min_by(|a, b| a.r[0].partial_cmp(&b.r[0]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(&rs[l.first].1);
            TextLine { rect: gv.rect_to_display(l.r), text: line_text(&rs, l), style: style_of(lead) }
        })
        .collect())
}

fn is_ours(lo: &Document, o: &Object) -> bool {
    let Ok(id) = o.as_reference() else { return false };
    match lo.get_object(id) {
        Ok(Object::Stream(s)) => s.dict.has(b"PEWrap") || s.dict.has(b"PEObj") || s.dict.has(b"PEDeco") || s.dict.has(b"PEOcr"),
        _ => false,
    }
}

const RES_KINDS: &[&[u8]] = &[b"Font", b"XObject", b"ExtGState", b"ColorSpace", b"Pattern", b"Shading", b"Properties"];

/// Replace the original text inside `rect` (display) on `page` with `text` in `style`.
#[allow(clippy::too_many_arguments)]
pub fn replace_line(lo: &mut Document, pdfium: &'static Pdfium, page: usize, page_info: &PageInfo, gv: &PageGeom, gn: &PageGeom, rect: [f32; 4], text: &str, style: &TextStyle) -> Result<()> {
    let page_id = page_info.id;
    // 1. a one-page copy holding only the page's original content
    let mut tmp = crate::pages::extract(lo, &[page])?;
    let tmp_page = *tmp.get_pages().get(&1).ok_or_else(|| anyhow!("임시 페이지를 만들 수 없음"))?;
    let originals: Vec<Object> = crate::content::content_ids(&tmp, tmp_page)?.into_iter().filter(|o| !is_ours(&tmp, o)).collect();
    if originals.is_empty() {
        bail!("이 페이지에는 수정할 원본 글자가 없음");
    }
    {
        let pd = get_dict_mut(&mut tmp, tmp_page)?;
        pd.set("Contents", Object::Array(originals));
        pd.remove(b"Annots");
    }
    let mut bytes = Vec::new();
    tmp.save_to(&mut bytes).map_err(|e| anyhow!("{e}"))?;

    // 2. PDFium removes the text objects of the line and regenerates the content
    let target = gv.rect_to_user(rect);
    let (tl, tb, tr, tt) = (target[0].min(target[2]), target[1].min(target[3]), target[0].max(target[2]), target[1].max(target[3]));
    let pdoc = pdfium.load_pdf_from_byte_vec(bytes, None).map_err(|e| anyhow!("PDFium에서 페이지를 열 수 없음: {e:?}"))?;
    let out = {
        let mut pg = pdoc.pages().get(0).map_err(|e| anyhow!("{e:?}"))?;
        let rs = runs(&pg);
        let mut kill: Vec<usize> = rs
            .iter()
            .filter(|(_, r)| {
                let cy = (r.r[1] + r.r[3]) / 2.0;
                let h_ov = r.r[2].min(tr) - r.r[0].max(tl);
                cy >= tb - 0.5 && cy <= tt + 0.5 && h_ov > 0.0
            })
            .map(|(i, _)| *i)
            .collect();
        if kill.is_empty() {
            bail!("선택한 줄의 원본 글자를 찾지 못함");
        }
        kill.sort_unstable();
        for i in kill.into_iter().rev() {
            pg.objects_mut().remove_object_at_index(i).map_err(|e| anyhow!("원본 글자를 지울 수 없음: {e:?}"))?;
        }
        drop(pg);
        pdoc.save_to_bytes().map_err(|e| anyhow!("{e:?}"))?
    };
    drop(pdoc);

    // 3. bring the regenerated streams and any new resources back into the document
    let res_doc = Document::load_mem(&out).map_err(|e| anyhow!("수정된 페이지를 읽을 수 없음: {e}"))?;
    let res_page = *res_doc.get_pages().get(&1).ok_or_else(|| anyhow!("수정된 페이지가 없음"))?;
    let skip_pages: Vec<ObjectId> = res_doc.get_pages().values().copied().collect();
    let mut map = HashMap::new();
    let new_streams: Vec<Object> = crate::content::content_ids(&res_doc, res_page)?
        .iter()
        .map(|o| crate::clip::copy_obj(o, &res_doc, lo, &mut map, &skip_pages))
        .filter(|o| !matches!(o, Object::Null))
        .collect();
    let new_res: Option<Dictionary> = get_dict(&res_doc, res_page).ok().and_then(|d| dict_get(&res_doc, d, b"Resources")).and_then(|o| o.as_dict().ok()).cloned();
    if let Some(nr) = new_res {
        let mut adds: Vec<(Vec<u8>, Vec<u8>, Object)> = Vec::new();
        {
            let cur = crate::content::page_resources_mut(lo, page_id)?.clone();
            for kind in RES_KINDS {
                let Some(Object::Dictionary(nd)) = dict_get(&res_doc, &nr, kind).cloned() else { continue };
                let existing: Option<Dictionary> = dict_get(lo, &cur, kind).and_then(|o| o.as_dict().ok()).cloned();
                for (name, v) in nd.iter() {
                    if existing.as_ref().map(|e| e.has(name)).unwrap_or(false) {
                        continue;
                    }
                    adds.push((kind.to_vec(), name.clone(), v.clone()));
                }
            }
        }
        for (kind, name, v) in adds {
            let copied = crate::clip::copy_obj(&v, &res_doc, lo, &mut map, &skip_pages);
            let res = crate::content::page_resources_mut(lo, page_id)?;
            let sub = match res.get(&kind) {
                Ok(Object::Dictionary(d)) => d.clone(),
                Ok(Object::Reference(r)) => {
                    let r = *r;
                    match lo.get_object(r) {
                        Ok(Object::Dictionary(d)) => d.clone(),
                        _ => Dictionary::new(),
                    }
                }
                _ => Dictionary::new(),
            };
            let mut sub = sub;
            sub.set(name, copied);
            let res = crate::content::page_resources_mut(lo, page_id)?;
            res.set(kind, Object::Dictionary(sub));
        }
    }
    let items = crate::content::content_ids(lo, page_id)?;
    let first_orig = items.iter().position(|o| !is_ours(lo, o)).unwrap_or(items.len());
    let mut rebuilt: Vec<Object> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        if i == first_orig {
            rebuilt.extend(new_streams.iter().cloned());
        }
        if is_ours(lo, it) {
            rebuilt.push(it.clone());
        }
    }
    if first_orig >= items.len() {
        rebuilt.splice(0..0, new_streams.iter().cloned());
    }
    crate::content::set_contents(lo, page_id, rebuilt)?;

    // 4. the new text as an editable text object at the same place
    if !text.trim().is_empty() {
        let mut m = ObjModel { kind: "text".into(), rect: [rect[0] - 2.0, rect[1] - 2.0, rect[0], rect[1]], text: text.to_string(), style: style.clone(), opacity: 1.0, image: None, fill: None, border: None, border_width: 0.0 };
        m.rect = objects::fit_text_rect(&m)?;
        objects::add(lo, page_info, gv, gn, &m)?;
    }
    Ok(())
}
