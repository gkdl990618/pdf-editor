//! Page decorations: watermark, background, header & footer, page numbers, Bates numbers.

use crate::content::*;
use crate::doc::PageInfo;
use crate::fonts::*;
use crate::geom::*;
use crate::util::*;
use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct DecoParams {
    /// watermark | background | header | pagenum | bates
    pub kind: String,
    pub range: String,
    /// all | odd | even
    pub subset: String,
    pub text: String,
    pub style: TextStyle,
    pub image: Option<String>,
    /// image width as percent of page width
    pub image_scale: f32,
    pub fill: Option<String>,
    pub opacity: f32,
    pub rotation: f32,
    pub behind: bool,
    /// tl tc tr ml mc mr bl bc br
    pub position: String,
    pub offset_x: f32,
    pub offset_y: f32,
    /// left, top, right, bottom (points)
    pub margin: [f32; 4],
    /// header left/center/right, footer left/center/right
    pub hf: Vec<String>,
    /// e.g. "{n}", "{n} / {total}", "- {n} -", "Page {n}"
    pub num_format: String,
    /// 1 | i | I | a | A
    pub num_style: String,
    pub start: u32,
    pub prefix: String,
    pub suffix: String,
    pub digits: u32,
    pub file_name: String,
    /// watermark text width as percent of the page width (0 = use style.size)
    pub text_scale: f32,
    /// image stored in the PDF (internal)
    #[serde(skip)]
    pub image_obj: Option<ObjectId>,
}

impl Default for DecoParams {
    fn default() -> Self {
        DecoParams {
            kind: "watermark".into(),
            range: String::new(),
            subset: "all".into(),
            text: String::new(),
            style: TextStyle { size: 48.0, color: "#9E9E9E".into(), ..Default::default() },
            image: None,
            image_scale: 50.0,
            fill: None,
            opacity: 0.5,
            rotation: 0.0,
            behind: false,
            position: "mc".into(),
            offset_x: 0.0,
            offset_y: 0.0,
            margin: [36.0, 30.0, 36.0, 30.0],
            hf: vec![String::new(); 6],
            num_format: "{n}".into(),
            num_style: "1".into(),
            start: 1,
            prefix: String::new(),
            suffix: String::new(),
            digits: 6,
            file_name: String::new(),
            text_scale: 0.0,
            image_obj: None,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct DecoInfo {
    pub id: String,
    pub kind: String,
    pub params: DecoParams,
    pub pages: Vec<usize>,
}

fn xname(id: &str) -> String {
    format!("PEd_{id}")
}

pub fn selected_pages(p: &DecoParams, count: usize) -> Result<Vec<usize>> {
    let mut idx = parse_ranges(&p.range, count)?;
    match p.subset.as_str() {
        "odd" => idx.retain(|i| i % 2 == 0),
        "even" => idx.retain(|i| i % 2 == 1),
        _ => {}
    }
    idx.sort_unstable();
    idx.dedup();
    if idx.is_empty() {
        return Err(anyhow!("적용할 페이지가 없음"));
    }
    Ok(idx)
}

fn fmt_num(style: &str, n: u32) -> String {
    match style {
        "i" => roman(n, false),
        "I" => roman(n, true),
        "a" => alpha(n, false),
        "A" => alpha(n, true),
        _ => n.to_string(),
    }
}

fn subst(s: &str, page_no: u32, total: u32, file: &str) -> String {
    s.replace("<<page>>", &page_no.to_string())
        .replace("<<pages>>", &total.to_string())
        .replace("<<date>>", &chrono::Local::now().format("%Y-%m-%d").to_string())
        .replace("<<file>>", file)
}

/// Anchor of a block (w x h) on a page (W x H) in local page coordinates (y up). Returns bottom-left.
fn anchor(pos: &str, pw: f32, ph: f32, w: f32, h: f32, m: [f32; 4], ox: f32, oy: f32) -> (f32, f32) {
    let col = pos.chars().nth(1).unwrap_or('c');
    let row = pos.chars().next().unwrap_or('m');
    let x = match col {
        'l' => m[0],
        'r' => pw - m[2] - w,
        _ => (pw - w) / 2.0,
    };
    let y = match row {
        't' => ph - m[1] - h,
        'b' => m[3],
        _ => (ph - h) / 2.0,
    };
    (x + ox, y - oy)
}

struct TextItem {
    text: String,
    pos: String,
}

/// Draw a text block at an anchor (optionally rotated about its center).
#[allow(clippy::too_many_arguments)]
fn draw_text_item(c: &mut Content, fs: &mut FontSet, st: &TextStyle, text: &str, pos: &str, pw: f32, ph: f32, margin: [f32; 4], ox: f32, oy: f32, rotation: f32) -> Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let f = fs.style_font(st)?;
    let mut st2 = st.clone();
    st2.align = match pos.chars().nth(1) {
        Some('l') => "left",
        Some('r') => "right",
        _ => "center",
    }
    .into();
    let (lines, w, h) = measure_block(fs, f, text, &st2, None);
    let (x, y) = anchor(pos, pw, ph, w, h, margin, ox, oy);
    if rotation.abs() > 0.01 {
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        let m = mat_mul(&mat_mul(&translate(-w / 2.0, -h / 2.0), &rot_matrix(rotation)), &translate(cx, cy));
        c.q().cm(&m);
        fs.draw_lines(c, f, &lines, &st2, 0.0, h, w);
        c.qq();
    } else {
        fs.draw_lines(c, f, &lines, &st2, x, y + h, w);
    }
    Ok(())
}

pub fn apply(lo: &mut Document, pages: &[PageInfo], p: &DecoParams) -> Result<String> {
    let idx = selected_pages(p, pages.len())?;
    let id: String = new_id()[..12].to_string();
    let mut params = p.clone();
    // embed the image once
    if let Some(path) = &p.image {
        let emb = crate::images::embed_image_file(lo, std::path::Path::new(path), false)?;
        params.image_obj = Some(emb.id);
    }
    let mut info = params.clone();
    info.image = None;
    let info_json = serde_json::to_string(&info)?;
    let font_res = lo.add_object(Dictionary::new());
    let mut fs = FontSet::new();
    let total = pages.len() as u32;
    let mut cache: HashMap<String, ObjectId> = HashMap::new();
    for (k, &i) in idx.iter().enumerate() {
        let pi = &pages[i];
        let gn = PageGeom { crop: pi.crop, rot: pi.rot };
        let (pw, ph) = gn.display_size();
        let static_content = matches!(params.kind.as_str(), "watermark" | "background");
        let key = format!("{pw:.1}x{ph:.1}");
        let xo = if static_content && cache.contains_key(&key) {
            cache[&key]
        } else {
            let mut c = Content::new();
            let mut res = Res::default();
            if params.opacity < 0.999 {
                let g = res.alpha(params.opacity, params.opacity, false);
                c.gs(&g);
            }
            match params.kind.as_str() {
                "background" => {
                    if let Some(img) = params.image_obj {
                        let (iw, ih) = crate::images::image_object_size(lo, img).unwrap_or((pw, ph));
                        let s = (pw / iw).max(ph / ih) * (params.image_scale.max(1.0) / 100.0);
                        let (w, h) = (iw * s, ih * s);
                        res.xobjects.push(("Im0".into(), img));
                        c.q().cm(&[w, 0.0, 0.0, h, (pw - w) / 2.0, (ph - h) / 2.0]).do_xobject("Im0").qq();
                    } else {
                        let col = parse_color(params.fill.as_deref().unwrap_or("#FFFFFF")).unwrap_or([1.0; 3]);
                        c.fill_color(col).rect(0.0, 0.0, pw, ph).fill();
                    }
                }
                "watermark" => {
                    if let Some(img) = params.image_obj {
                        let (iw, ih) = crate::images::image_object_size(lo, img).unwrap_or((100.0, 100.0));
                        let w = pw * params.image_scale.clamp(1.0, 400.0) / 100.0;
                        let h = w * ih / iw;
                        let (x, y) = anchor(&params.position, pw, ph, w, h, params.margin, params.offset_x, params.offset_y);
                        let m = mat_mul(&mat_mul(&mat_mul(&scale(w, h), &translate(-w / 2.0, -h / 2.0)), &rot_matrix(params.rotation)), &translate(x + w / 2.0, y + h / 2.0));
                        res.xobjects.push(("Im0".into(), img));
                        c.q().cm(&m).do_xobject("Im0").qq();
                    } else {
                        let mut st = params.style.clone();
                        if params.text_scale > 0.0 {
                            let f = fs.style_font(&st)?;
                            let widest = params.text.split('\n').map(|l| fs.measure(f, l)).fold(1.0f32, f32::max);
                            st.size = (pw * params.text_scale / 100.0) / widest * 1000.0;
                        }
                        draw_text_item(&mut c, &mut fs, &st, &params.text, &params.position, pw, ph, params.margin, params.offset_x, params.offset_y, params.rotation)?;
                    }
                }
                "header" => {
                    let positions = ["tl", "tc", "tr", "bl", "bc", "br"];
                    let page_no = params.start.max(1) + k as u32 - 1 + 1;
                    for (n, pos) in positions.iter().enumerate() {
                        let t = params.hf.get(n).cloned().unwrap_or_default();
                        let item = TextItem { text: subst(&t, page_no, total, &params.file_name), pos: pos.to_string() };
                        draw_text_item(&mut c, &mut fs, &params.style, &item.text, &item.pos, pw, ph, params.margin, 0.0, 0.0, 0.0)?;
                    }
                }
                "pagenum" => {
                    let n = params.start.max(1) + k as u32;
                    let tot = params.start.max(1) + idx.len() as u32 - 1;
                    let fmt_s = if params.num_format.is_empty() { "{n}" } else { &params.num_format };
                    let t = fmt_s.replace("{n}", &fmt_num(&params.num_style, n)).replace("{total}", &fmt_num(&params.num_style, tot));
                    draw_text_item(&mut c, &mut fs, &params.style, &t, &params.position, pw, ph, params.margin, params.offset_x, params.offset_y, 0.0)?;
                }
                "bates" => {
                    let n = params.start + k as u32;
                    let t = format!("{}{:0width$}{}", params.prefix, n, params.suffix, width = params.digits.min(12) as usize);
                    draw_text_item(&mut c, &mut fs, &params.style, &t, &params.position, pw, ph, params.margin, params.offset_x, params.offset_y, 0.0)?;
                }
                other => return Err(anyhow!("알 수 없는 꾸미기 종류: {other}")),
            }
            let mut extra = Dictionary::new();
            extra.set("PEDecoInfo", Object::string_literal(info_json.clone()));
            let mut rd = res.to_dict();
            rd.set("Font", font_res);
            let mut d = Dictionary::new();
            d.set("Type", name("XObject"));
            d.set("Subtype", name("Form"));
            d.set("FormType", 1);
            d.set("BBox", rect_obj([0.0, 0.0, pw, ph]));
            d.set("Resources", rd);
            for (k2, v) in extra.iter() {
                d.set(k2.clone(), v.clone());
            }
            let xo = lo.add_object(flate_stream(d, c.s.as_bytes()));
            if static_content {
                cache.insert(key.clone(), xo);
            }
            xo
        };
        ensure_wrapped(lo, pi.id)?;
        add_page_xobject(lo, pi.id, &xname(&id), xo)?;
        let m = gn.box_matrix([0.0, 0.0, pw, ph]);
        let content = format!("q {} {} {} {} {} {} cm /{} Do Q\n", fmt(m[0]), fmt(m[1]), fmt(m[2]), fmt(m[3]), fmt(m[4]), fmt(m[5]), xname(&id));
        let mut sd = Dictionary::new();
        sd.set("PEDeco", Object::string_literal(id.clone()));
        sd.set("PEDecoKind", Object::string_literal(params.kind.clone()));
        let sid = lo.add_object(Stream::new(sd, content.into_bytes()));
        let mut items = content_ids(lo, pi.id)?;
        if params.kind == "background" || params.behind {
            items.insert(0, Object::Reference(sid));
        } else {
            items.push(Object::Reference(sid));
        }
        set_contents(lo, pi.id, items)?;
    }
    // now that all glyphs are known, embed the fonts
    let fonts = fs.write_all(lo)?;
    let mut fd = Dictionary::new();
    for (n, fid) in fonts {
        fd.set(n.into_bytes(), fid);
    }
    lo.objects.insert(font_res, Object::Dictionary(fd));
    Ok(id)
}

fn deco_streams(lo: &Document, page_id: ObjectId) -> Vec<(ObjectId, String, String)> {
    let mut out = Vec::new();
    let Ok(items) = content_ids(lo, page_id) else { return out };
    for it in items {
        let Ok(sid) = it.as_reference() else { continue };
        let Ok(Object::Stream(s)) = lo.get_object(sid) else { continue };
        let Some(id) = s.dict.get(b"PEDeco").ok().and_then(|o| o.as_str().ok()).map(|b| String::from_utf8_lossy(b).into_owned()) else { continue };
        let kind = s.dict.get(b"PEDecoKind").ok().and_then(|o| o.as_str().ok()).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        out.push((sid, id, kind));
    }
    out
}

pub fn list(lo: &Document, pages: &[PageInfo]) -> Vec<DecoInfo> {
    let mut map: BTreeMap<String, DecoInfo> = BTreeMap::new();
    for (i, p) in pages.iter().enumerate() {
        for (_sid, id, kind) in deco_streams(lo, p.id) {
            let e = map.entry(id.clone()).or_insert_with(|| {
                let params = page_xobject_info(lo, p.id, &xname(&id)).unwrap_or_default();
                DecoInfo { id: id.clone(), kind: kind.clone(), params, pages: vec![] }
            });
            e.pages.push(i);
        }
    }
    map.into_values().collect()
}

fn page_xobject_info(lo: &Document, page_id: ObjectId, res_name: &str) -> Option<DecoParams> {
    let page = get_dict(lo, page_id).ok()?;
    let res = dict_get(lo, page, b"Resources")?.as_dict().ok()?;
    let xo = dict_get(lo, res, b"XObject")?.as_dict().ok()?;
    let xid = xo.get(res_name.as_bytes()).ok()?.as_reference().ok()?;
    let d = get_dict(lo, xid).ok()?;
    serde_json::from_slice(d.get(b"PEDecoInfo").ok()?.as_str().ok()?).ok()
}

/// Remove decorations by id (or every decoration of `kind` when ids is empty).
pub fn remove(lo: &mut Document, pages: &[PageInfo], ids: &[String], kind: Option<&str>) -> Result<usize> {
    let mut removed = 0;
    for p in pages {
        let streams = deco_streams(lo, p.id);
        let targets: Vec<(ObjectId, String)> = streams
            .into_iter()
            .filter(|(_, id, k)| if ids.is_empty() { kind.map(|kk| kk == k).unwrap_or(true) } else { ids.contains(id) })
            .map(|(s, id, _)| (s, id))
            .collect();
        if targets.is_empty() {
            continue;
        }
        let tset: Vec<ObjectId> = targets.iter().map(|t| t.0).collect();
        let items: Vec<Object> = content_ids(lo, p.id)?.into_iter().filter(|o| o.as_reference().map(|r| !tset.contains(&r)).unwrap_or(true)).collect();
        set_contents(lo, p.id, items)?;
        for (_, id) in &targets {
            remove_page_xobject(lo, p.id, &xname(id))?;
        }
        removed += targets.len();
    }
    Ok(removed)
}
