//! Edit objects added from the 편집 tab (text / image), stored as page-content form XObjects
//! that PDF editor can find again, move, resize, edit and delete.

use crate::content::*;
use crate::doc::PageInfo;
use crate::fonts::*;
use crate::geom::*;
use crate::util::*;
use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ObjModel {
    /// "text" | "image"
    pub kind: String,
    /// display rect (view)
    pub rect: [f32; 4],
    pub text: String,
    pub style: TextStyle,
    pub opacity: f32,
    /// image file (creation only)
    pub image: Option<String>,
    pub fill: Option<String>,
    pub border: Option<String>,
    pub border_width: f32,
}

impl Default for ObjModel {
    fn default() -> Self {
        ObjModel { kind: "text".into(), rect: [0.0; 4], text: String::new(), style: TextStyle::default(), opacity: 1.0, image: None, fill: None, border: None, border_width: 1.0 }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct ObjInfo {
    pub id: String,
    pub model: ObjModel,
}

fn xname(id: &str) -> String {
    format!("PEo_{id}")
}

fn build_xobject(lo: &mut Document, m: &ObjModel, w: f32, h: f32, image_id: Option<ObjectId>, reuse: Option<ObjectId>) -> Result<ObjectId> {
    let mut info = m.clone();
    info.rect = [0.0; 4];
    info.image = None;
    let mut extra = Dictionary::new();
    extra.set("PEObjInfo", Object::string_literal(serde_json::to_string(&info)?));
    let mut c = Content::new();
    let mut res = Res::default();
    let bbox;
    if m.kind == "image" {
        let img = image_id.ok_or_else(|| anyhow!("이미지가 없음"))?;
        extra.set("PEImage", img);
        res.xobjects.push(("Im0".into(), img));
        if m.opacity < 0.999 {
            let g = res.alpha(m.opacity, m.opacity, false);
            c.gs(&g);
        }
        c.do_xobject("Im0");
        bbox = [0.0, 0.0, 1.0, 1.0];
    } else {
        let mut fs = FontSet::new();
        if m.opacity < 0.999 {
            let g = res.alpha(m.opacity, m.opacity, false);
            c.gs(&g);
        }
        if let Some(f) = &m.fill {
            c.fill_color(parse_color(f).unwrap_or([1.0; 3])).rect(0.0, 0.0, w, h).fill();
        }
        if let Some(b) = &m.border {
            let bw = m.border_width.max(0.1);
            c.stroke_color(parse_color(b).unwrap_or([0.0; 3])).line_width(bw).rect(bw / 2.0, bw / 2.0, w - bw, h - bw).stroke();
        }
        let pad = 2.0;
        let f = fs.style_font(&m.style)?;
        let (lines, _, _) = measure_block(&mut fs, f, &m.text, &m.style, Some((w - pad * 2.0).max(m.style.size)));
        fs.draw_lines(&mut c, f, &lines, &m.style, pad, h - pad, w - pad * 2.0);
        res.fonts = fs.write_all(lo)?;
        bbox = [0.0, 0.0, w, h];
    }
    let id = add_form(lo, bbox, &c, &res, None, Some(extra));
    if let Some(old) = reuse {
        let obj = lo.objects.remove(&id).unwrap();
        lo.objects.insert(old, obj);
        Ok(old)
    } else {
        Ok(id)
    }
}

fn placement_matrix(gn: &PageGeom, nd: [f32; 4], kind: &str) -> Matrix {
    let bm = gn.box_matrix(nd);
    if kind == "image" {
        mat_mul(&scale(nd[2] - nd[0], nd[3] - nd[1]), &bm)
    } else {
        bm
    }
}

fn placement_content(m: &Matrix, id: &str) -> Vec<u8> {
    format!("q {} {} {} {} {} {} cm /{} Do Q\n", fmt(m[0]), fmt(m[1]), fmt(m[2]), fmt(m[3]), fmt(m[4]), fmt(m[5]), xname(id)).into_bytes()
}

/// Auto-size a text box: returns the display rect fitting the text (keeps top-left).
pub fn fit_text_rect(m: &ObjModel) -> Result<[f32; 4]> {
    let mut fs = FontSet::new();
    let f = fs.style_font(&m.style)?;
    let max_w = if m.rect[2] - m.rect[0] > 4.0 { Some(m.rect[2] - m.rect[0] - 4.0) } else { None };
    let (_, w, h) = measure_block(&mut fs, f, &m.text, &m.style, max_w);
    let w = if max_w.is_some() { m.rect[2] - m.rect[0] } else { w + 6.0 };
    Ok([m.rect[0], m.rect[1], m.rect[0] + w.max(m.style.size), m.rect[1] + h.max(m.style.size) + 4.0])
}

pub fn add(lo: &mut Document, page: &PageInfo, gv: &PageGeom, gn: &PageGeom, m: &ObjModel) -> Result<String> {
    ensure_wrapped(lo, page.id)?;
    let id: String = new_id()[..12].to_string();
    let user = gv.rect_to_user(m.rect);
    let nd = gn.rect_to_display(user);
    let (w, h) = (nd[2] - nd[0], nd[3] - nd[1]);
    let image_id = match (&m.kind[..], &m.image) {
        ("image", Some(p)) => Some(crate::images::embed_image_file(lo, std::path::Path::new(p), false)?.id),
        ("image", None) => return Err(anyhow!("이미지 파일을 선택하세요")),
        _ => None,
    };
    let xo = build_xobject(lo, m, w, h, image_id, None)?;
    add_page_xobject(lo, page.id, &xname(&id), xo)?;
    let mtx = placement_matrix(gn, nd, &m.kind);
    let mut sd = Dictionary::new();
    sd.set("PEObj", Object::string_literal(id.clone()));
    let sid = lo.add_object(Stream::new(sd, placement_content(&mtx, &id)));
    let mut items = content_ids(lo, page.id)?;
    // keep our objects before the closing wrap 'Q'? The wrap closes original content; objects come after it.
    items.push(Object::Reference(sid));
    set_contents(lo, page.id, items)?;
    Ok(id)
}

struct Found {
    stream_id: ObjectId,
    xobj_id: ObjectId,
    matrix: Matrix,
    model: ObjModel,
    bbox: [f32; 4],
    image: Option<ObjectId>,
}

fn parse_matrix(content: &[u8]) -> Option<Matrix> {
    let s = String::from_utf8_lossy(content);
    let toks: Vec<&str> = s.split_whitespace().collect();
    let i = toks.iter().position(|t| *t == "cm")?;
    if i < 6 {
        return None;
    }
    let v: Vec<f32> = toks[i - 6..i].iter().filter_map(|t| t.parse().ok()).collect();
    if v.len() == 6 {
        Some([v[0], v[1], v[2], v[3], v[4], v[5]])
    } else {
        None
    }
}

fn page_xobject(lo: &Document, page_id: ObjectId, res_name: &str) -> Option<ObjectId> {
    let page = get_dict(lo, page_id).ok()?;
    let res = dict_get(lo, page, b"Resources")?.as_dict().ok()?;
    let xo = dict_get(lo, res, b"XObject")?.as_dict().ok()?;
    xo.get(res_name.as_bytes()).ok()?.as_reference().ok()
}

fn find_all(lo: &Document, page_id: ObjectId) -> Vec<(String, Found)> {
    let mut out = Vec::new();
    let Ok(items) = content_ids(lo, page_id) else { return out };
    for it in items {
        let Ok(sid) = it.as_reference() else { continue };
        let Ok(Object::Stream(s)) = lo.get_object(sid) else { continue };
        let Some(id) = s.dict.get(b"PEObj").ok().and_then(|o| o.as_str().ok()).map(|b| String::from_utf8_lossy(b).into_owned()) else { continue };
        let content = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
        let Some(matrix) = parse_matrix(&content) else { continue };
        let Some(xid) = page_xobject(lo, page_id, &xname(&id)) else { continue };
        let Ok(xd) = get_dict(lo, xid) else { continue };
        let model: ObjModel = xd.get(b"PEObjInfo").ok().and_then(|o| o.as_str().ok()).and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
        let bbox = get_rect(lo, xd, b"BBox").unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let image = xd.get(b"PEImage").ok().and_then(|o| o.as_reference().ok());
        out.push((id, Found { stream_id: sid, xobj_id: xid, matrix, model, bbox, image }));
    }
    out
}

pub fn list(lo: &Document, page_id: ObjectId, gv: &PageGeom) -> Vec<ObjInfo> {
    find_all(lo, page_id)
        .into_iter()
        .map(|(id, f)| {
            let ub = mat_rect_bbox(&f.matrix, f.bbox);
            let mut model = f.model;
            model.rect = gv.rect_to_display(ub);
            ObjInfo { id, model }
        })
        .collect()
}

pub fn update(lo: &mut Document, page: &PageInfo, gv: &PageGeom, gn: &PageGeom, id: &str, new_rect: Option<[f32; 4]>, dx: f32, dy: f32, model: Option<&ObjModel>) -> Result<()> {
    let (_, f) = find_all(lo, page.id).into_iter().find(|(i, _)| i == id).ok_or_else(|| anyhow!("개체를 찾을 수 없음"))?;
    let cur_rect = gv.rect_to_display(mat_rect_bbox(&f.matrix, f.bbox));
    let mut rect = new_rect.unwrap_or([cur_rect[0] + dx, cur_rect[1] + dy, cur_rect[2] + dx, cur_rect[3] + dy]);
    let mut m = model.cloned().unwrap_or(f.model.clone());
    m.kind = f.model.kind.clone();
    if m.kind == "text" && model.is_some() && new_rect.is_none() {
        // text edits keep the width, grow/shrink height to fit
        let mut probe = m.clone();
        probe.rect = rect;
        let fit = fit_text_rect(&probe)?;
        rect[3] = rect[3].max(fit[3]);
    }
    let user = gv.rect_to_user(rect);
    let nd = gn.rect_to_display(user);
    let (w, h) = (nd[2] - nd[0], nd[3] - nd[1]);
    if m.kind == "text" || model.is_some() {
        build_xobject(lo, &m, w, h, f.image, Some(f.xobj_id))?;
    }
    let mtx = placement_matrix(gn, nd, &m.kind);
    if let Ok(Object::Stream(s)) = lo.get_object_mut(f.stream_id) {
        s.dict.remove(b"Filter");
        s.set_content(placement_content(&mtx, id));
    }
    Ok(())
}

pub fn delete(lo: &mut Document, page_id: ObjectId, id: &str) -> Result<()> {
    let found = find_all(lo, page_id);
    let (_, f) = found.into_iter().find(|(i, _)| i == id).ok_or_else(|| anyhow!("개체를 찾을 수 없음"))?;
    let items: Vec<Object> = content_ids(lo, page_id)?.into_iter().filter(|o| o.as_reference().map(|r| r != f.stream_id).unwrap_or(true)).collect();
    set_contents(lo, page_id, items)?;
    remove_page_xobject(lo, page_id, &xname(id))?;
    Ok(())
}

/// The picture of an image object as an encoded file: (bytes, extension). Used for copy & paste.
pub fn image_file(lo: &Document, page_id: ObjectId, id: &str) -> Result<(Vec<u8>, &'static str)> {
    let (_, f) = find_all(lo, page_id).into_iter().find(|(i, _)| i == id).ok_or_else(|| anyhow!("개체를 찾을 수 없음"))?;
    let img_id = f.image.ok_or_else(|| anyhow!("이미지 개체가 아님"))?;
    crate::images::export_image(lo, img_id)
}
