//! Annotations: creation, appearance generation, listing, editing, erasing.

use crate::content::*;
use crate::doc::PageInfo;
use crate::fonts::*;
use crate::geom::*;
use crate::util::*;
use anyhow::{anyhow, bail, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct StampModel {
    /// standard | dynamic | seal | image | drawn | typed
    pub kind: String,
    pub text: String,
    pub sub: String,
    pub color: String,
    pub image: Option<String>,
    /// drawn signature strokes, normalized 0..1 (y down)
    pub paths: Vec<Vec<[f32; 2]>>,
    pub stroke: f32,
    pub style: Option<TextStyle>,
    /// rect | round | circle | ellipse | none
    pub shape: String,
    pub white_to_alpha: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct MeasureModel {
    pub from_value: f32,
    pub from_unit: String,
    pub to_value: f32,
    pub to_unit: String,
    pub precision: u32,
    pub label: String,
    pub value: String,
}

impl Default for MeasureModel {
    fn default() -> Self {
        MeasureModel { from_value: 1.0, from_unit: "mm".into(), to_value: 1.0, to_unit: "mm".into(), precision: 2, label: String::new(), value: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AnnotModel {
    pub kind: String,
    pub rect: [f32; 4],
    pub rects: Vec<[f32; 4]>,
    pub paths: Vec<Vec<[f32; 2]>>,
    pub points: Vec<[f32; 2]>,
    pub color: String,
    pub fill: Option<String>,
    pub opacity: f32,
    pub width: f32,
    pub dash: bool,
    pub contents: String,
    pub author: String,
    pub text: String,
    pub style: Option<TextStyle>,
    pub variant: String,
    pub start_arrow: String,
    pub end_arrow: String,
    pub stamp: Option<StampModel>,
    pub measure: Option<MeasureModel>,
    pub uri: Option<String>,
    pub dest_page: Option<usize>,
    pub border: bool,
    pub file_path: Option<String>,
    pub file_name: Option<String>,
    /// internal: FreeText box in user space
    #[serde(skip_serializing_if = "Option::is_none")]
    pub box_user: Option<[f32; 4]>,
}

impl Default for AnnotModel {
    fn default() -> Self {
        AnnotModel {
            kind: String::new(),
            rect: [0.0; 4],
            rects: vec![],
            paths: vec![],
            points: vec![],
            color: "#FFD54F".into(),
            fill: None,
            opacity: 1.0,
            width: 1.0,
            dash: false,
            contents: String::new(),
            author: String::new(),
            text: String::new(),
            style: None,
            variant: String::new(),
            start_arrow: "None".into(),
            end_arrow: "None".into(),
            stamp: None,
            measure: None,
            uri: None,
            dest_page: None,
            border: false,
            file_path: None,
            file_name: None,
            box_user: None,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct AnnotInfo {
    pub id: String,
    pub subtype: String,
    pub model: AnnotModel,
    /// true when PDF editor can regenerate its appearance
    pub editable: bool,
    pub modified: String,
    pub hidden: bool,
}

pub fn id_str(id: ObjectId) -> String {
    format!("{}_{}", id.0, id.1)
}

pub fn parse_id(s: &str) -> Result<ObjectId> {
    let (a, b) = s.split_once('_').ok_or_else(|| anyhow!("잘못된 주석 ID"))?;
    Ok((a.parse()?, b.parse()?))
}

fn subtype_for(kind: &str) -> &'static str {
    match kind {
        "highlight" | "area" => "Highlight",
        "underline" => "Underline",
        "strikeout" => "StrikeOut",
        "squiggly" => "Squiggly",
        "caret" => "Caret",
        "ink" => "Ink",
        "freetext" => "FreeText",
        "square" => "Square",
        "circle" => "Circle",
        "line" => "Line",
        "polygon" => "Polygon",
        "polyline" => "PolyLine",
        "note" => "Text",
        "stamp" => "Stamp",
        "file" => "FileAttachment",
        "link" => "Link",
        "distance" => "Line",
        "perimeter" => "PolyLine",
        "area_measure" => "Polygon",
        _ => "Square",
    }
}

fn kind_from_subtype(st: &str, it: Option<&str>) -> String {
    match (st, it) {
        ("Line", Some("LineDimension")) => "distance",
        ("PolyLine", Some("PolyLineDimension")) => "perimeter",
        ("Polygon", Some("PolygonDimension")) => "area_measure",
        ("Highlight", _) => "highlight",
        ("Underline", _) => "underline",
        ("StrikeOut", _) => "strikeout",
        ("Squiggly", _) => "squiggly",
        ("Caret", _) => "caret",
        ("Ink", _) => "ink",
        ("FreeText", _) => "freetext",
        ("Square", _) => "square",
        ("Circle", _) => "circle",
        ("Line", _) => "line",
        ("Polygon", _) => "polygon",
        ("PolyLine", _) => "polyline",
        ("Text", _) => "note",
        ("Stamp", _) => "stamp",
        ("FileAttachment", _) => "file",
        ("Link", _) => "link",
        (o, _) => return o.to_lowercase(),
    }
    .to_string()
}

fn color_obj(hex: &str) -> Object {
    let c = parse_color(hex).unwrap_or([0.0, 0.0, 0.0]);
    Object::Array(c.iter().map(|v| Object::Real(round3(*v))).collect())
}

fn quads_from_rects(gv: &PageGeom, gn: &PageGeom, rects: &[[f32; 4]]) -> Vec<f32> {
    let mut q = Vec::new();
    for r in rects {
        let u = gv.rect_to_user(*r);
        let d = gn.rect_to_display(u);
        let ul = gn.to_user(d[0], d[1]);
        let ur = gn.to_user(d[2], d[1]);
        let ll = gn.to_user(d[0], d[3]);
        let lr = gn.to_user(d[2], d[3]);
        q.extend_from_slice(&[ul.0, ul.1, ur.0, ur.1, ll.0, ll.1, lr.0, lr.1]);
    }
    q
}

fn bbox_pts(pts: &[[f32; 2]]) -> [f32; 4] {
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in pts {
        r[0] = r[0].min(p[0]);
        r[1] = r[1].min(p[1]);
        r[2] = r[2].max(p[0]);
        r[3] = r[3].max(p[1]);
    }
    if r[0] > r[2] {
        return [0.0; 4];
    }
    r
}

fn grow(r: [f32; 4], m: f32) -> [f32; 4] {
    [r[0] - m, r[1] - m, r[2] + m, r[3] + m]
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn unit_factor(unit: &str) -> f32 {
    // points per unit
    match unit {
        "in" => 72.0,
        "mm" => 72.0 / 25.4,
        "cm" => 72.0 / 2.54,
        "pt" => 1.0,
        _ => 72.0 / 25.4,
    }
}

pub fn measure_text(kind: &str, pts_user: &[[f32; 2]], mm: &MeasureModel) -> String {
    let len = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let k = mm.to_value / mm.from_value.max(1e-6) / unit_factor(&mm.from_unit);
    let prec = mm.precision.min(6) as usize;
    let label = if mm.label.is_empty() { String::new() } else { format!("{} ", mm.label) };
    match kind {
        "area_measure" => {
            let mut a = 0.0f32;
            for i in 0..pts_user.len() {
                let p = pts_user[i];
                let q = pts_user[(i + 1) % pts_user.len()];
                a += p[0] * q[1] - q[0] * p[1];
            }
            let v = (a / 2.0).abs() * k * k;
            format!("{label}{v:.prec$} {}²", mm.to_unit)
        }
        "perimeter" => {
            let v: f32 = pts_user.windows(2).map(|w| len(w[0], w[1])).sum::<f32>() * k;
            format!("{label}{v:.prec$} {}", mm.to_unit)
        }
        _ => {
            let v = if pts_user.len() >= 2 { len(pts_user[0], pts_user[1]) * k } else { 0.0 };
            format!("{label}{v:.prec$} {}", mm.to_unit)
        }
    }
}

fn measure_dict(mm: &MeasureModel) -> Dictionary {
    let k = mm.to_value / mm.from_value.max(1e-6) / unit_factor(&mm.from_unit);
    let mut x = Dictionary::new();
    x.set("Type", name("NumberFormat"));
    x.set("U", text_obj(&mm.to_unit));
    x.set("C", Object::Real(k));
    x.set("D", 10i64.pow(mm.precision.min(6)));
    let mut d = Dictionary::new();
    d.set("Type", name("Measure"));
    d.set("Subtype", name("RL"));
    d.set("R", text_obj(&format!("{} {} = {} {}", mm.from_value, mm.from_unit, mm.to_value, mm.to_unit)));
    d.set("X", Object::Array(vec![Object::Dictionary(x.clone())]));
    d.set("D", Object::Array(vec![Object::Dictionary(x.clone())]));
    d.set("A", Object::Array(vec![Object::Dictionary(x)]));
    d
}

/// Create an annotation from a UI model (display coordinates of the current view).
pub fn create(lo: &mut Document, page: &PageInfo, gv: &PageGeom, gn: &PageGeom, m: &AnnotModel) -> Result<ObjectId> {
    let subtype = subtype_for(&m.kind);
    let mut d = Dictionary::new();
    d.set("Type", name("Annot"));
    d.set("Subtype", name(subtype));
    d.set("P", page.id);
    d.set("NM", text_obj(&new_id()));
    let now = pdf_date_now();
    d.set("M", text_obj(&now));
    d.set("CreationDate", text_obj(&now));
    d.set("F", 4);
    if !m.author.is_empty() {
        d.set("T", text_obj(&m.author));
    }
    if !m.contents.is_empty() {
        d.set("Contents", text_obj(&m.contents));
    }
    if subtype != "Link" {
        d.set("C", color_obj(&m.color));
        if m.opacity < 0.999 {
            d.set("CA", Object::Real(m.opacity.clamp(0.05, 1.0)));
        }
    }
    let mut params = m.clone();
    params.rect = [0.0; 4];
    params.rects.clear();
    params.paths.clear();
    params.points.clear();
    params.file_path = None;
    let pts_user: Vec<[f32; 2]> = m.points.iter().map(|p| gv.pt_to_user(*p)).collect();
    let w = m.width.max(0.0);
    match m.kind.as_str() {
        "highlight" | "underline" | "strikeout" | "squiggly" | "area" => {
            let rects = if m.rects.is_empty() { vec![m.rect] } else { m.rects.clone() };
            let q = quads_from_rects(gv, gn, &rects);
            let pts: Vec<[f32; 2]> = q.chunks(2).map(|c| [c[0], c[1]]).collect();
            d.set("QuadPoints", floats_obj(&q));
            d.set("Rect", rect_obj(grow(bbox_pts(&pts), 1.0)));
        }
        "ink" => {
            let mut all = Vec::new();
            let list: Vec<Object> = m
                .paths
                .iter()
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let v: Vec<f32> = p.iter().flat_map(|pt| {
                        let u = gv.pt_to_user(*pt);
                        all.push(u);
                        [u[0], u[1]]
                    }).collect();
                    floats_obj(&v)
                })
                .collect();
            if list.is_empty() {
                bail!("그린 내용이 없음");
            }
            d.set("InkList", Object::Array(list));
            d.set("Rect", rect_obj(grow(bbox_pts(&all), w / 2.0 + 2.0)));
            d.set("BS", bs(w, false));
        }
        "square" | "circle" => {
            d.set("Rect", rect_obj(gv.rect_to_user(m.rect)));
            d.set("BS", bs(w, m.dash));
            if let Some(f) = &m.fill {
                d.set("IC", color_obj(f));
            }
        }
        "line" | "distance" => {
            if pts_user.len() < 2 {
                bail!("선의 두 점이 필요함");
            }
            d.set("L", floats_obj(&[pts_user[0][0], pts_user[0][1], pts_user[1][0], pts_user[1][1]]));
            d.set("BS", bs(w, m.dash));
            d.set("LE", Object::Array(vec![name(arrow_name(&m.start_arrow)), name(arrow_name(&m.end_arrow))]));
            let mut r = grow(bbox_pts(&pts_user[..2]), w * 4.0 + 8.0);
            if m.kind == "distance" {
                d.set("IT", name("LineDimension"));
                d.set("Cap", true);
                r = grow(r, 24.0);
            }
            d.set("Rect", rect_obj(r));
        }
        "polygon" | "polyline" | "perimeter" | "area_measure" => {
            if pts_user.len() < 2 {
                bail!("점이 부족함");
            }
            let v: Vec<f32> = pts_user.iter().flat_map(|p| [p[0], p[1]]).collect();
            d.set("Vertices", floats_obj(&v));
            d.set("BS", bs(w, m.dash));
            if let Some(f) = &m.fill {
                d.set("IC", color_obj(f));
            }
            let mut r = grow(bbox_pts(&pts_user), w * 2.0 + 4.0);
            if m.kind == "perimeter" {
                d.set("IT", name("PolyLineDimension"));
                r = grow(r, 30.0);
            }
            if m.kind == "area_measure" {
                d.set("IT", name("PolygonDimension"));
                r = grow(r, 30.0);
            }
            d.set("Rect", rect_obj(r));
        }
        "freetext" => {
            let mut disp_rect = m.rect;
            if m.variant == "typewriter" {
                let st = m.style.clone().unwrap_or_default();
                let mut fs = FontSet::new();
                let f = fs.style_font(&st)?;
                let (_, tw, th) = measure_block(&mut fs, f, &m.text, &st, None);
                disp_rect = [m.rect[0], m.rect[1], m.rect[0] + tw.max(st.size) + 6.0, m.rect[1] + th.max(st.size) + 6.0];
            }
            let bu = gv.rect_to_user(disp_rect);
            params.box_user = Some(bu);
            let it = match m.variant.as_str() {
                "callout" => "FreeTextCallout",
                "typewriter" => "FreeTextTypeWriter",
                _ => "FreeText",
            };
            d.set("IT", name(it));
            let st = m.style.clone().unwrap_or_default();
            let c = parse_color(&st.color).unwrap_or([0.0; 3]);
            d.set("DA", Object::string_literal(format!("/Helv {} Tf {} {} {} rg", fmt(st.size), fmt(c[0]), fmt(c[1]), fmt(c[2]))));
            d.set("Q", match st.align.as_str() { "center" => 1, "right" => 2, _ => 0 });
            d.set("Contents", text_obj(&m.text));
            d.set("BS", bs(if m.variant == "typewriter" { 0.0 } else { w }, m.dash));
            let mut r = bu;
            if m.variant == "callout" && pts_user.len() >= 2 {
                let attach = callout_attach(bu, pts_user[1]);
                d.set("CL", floats_obj(&[pts_user[0][0], pts_user[0][1], pts_user[1][0], pts_user[1][1], attach[0], attach[1]]));
                d.set("LE", name("OpenArrow"));
                r = union(r, bbox_pts(&pts_user));
            }
            d.set("Rect", rect_obj(grow(r, w + 6.0)));
        }
        "note" => {
            let p = m.points.first().copied().unwrap_or([m.rect[0], m.rect[1]]);
            let r = gv.rect_to_user([p[0], p[1], p[0] + 22.0, p[1] + 22.0]);
            d.set("Rect", rect_obj(r));
            d.set("Name", name(if m.variant.is_empty() { "Comment" } else { &m.variant }));
            d.set("Open", false);
        }
        "caret" => {
            d.set("Rect", rect_obj(gv.rect_to_user(m.rect)));
            d.set("Sy", name("None"));
        }
        "stamp" => {
            d.set("Rect", rect_obj(gv.rect_to_user(m.rect)));
            let st = m.stamp.clone().unwrap_or_default();
            let nm: String = st.text.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            d.set("Name", name(if nm.is_empty() { "Draft" } else { &nm }));
            if let Some(p) = &st.image {
                let emb = crate::images::embed_image_file(lo, std::path::Path::new(p), st.white_to_alpha)?;
                d.set("PEImage", emb.id);
                if let Some(s) = params.stamp.as_mut() {
                    s.image = None;
                }
            }
        }
        "file" => {
            let p = m.points.first().copied().unwrap_or([m.rect[0], m.rect[1]]);
            let r = gv.rect_to_user([p[0], p[1], p[0] + 16.0, p[1] + 22.0]);
            d.set("Rect", rect_obj(r));
            d.set("Name", name("Paperclip"));
            let path = m.file_path.clone().ok_or_else(|| anyhow!("첨부할 파일이 없음"))?;
            let bytes = std::fs::read(&path).map_err(|e| anyhow!("첨부 파일을 읽을 수 없음: {e}"))?;
            let fname = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            let fs_id = embed_file(lo, &fname, &bytes);
            d.set("FS", fs_id);
            d.set("Contents", text_obj(if m.contents.is_empty() { &fname } else { &m.contents }));
            params.file_name = Some(fname);
        }
        "link" => {
            d.set("Rect", rect_obj(gv.rect_to_user(m.rect)));
            set_link_action(&mut d, m, page, None)?;
            d.set("Border", Object::Array(vec![0.into(), 0.into(), Object::Real(if m.border { w } else { 0.0 })]));
            d.set("C", color_obj(&m.color));
            d.set("H", name("I"));
            d.set("F", 4);
        }
        other => bail!("지원하지 않는 주석 종류: {other}"),
    }
    if let Some(mm) = &m.measure {
        if matches!(m.kind.as_str(), "distance" | "perimeter" | "area_measure") {
            let txt = measure_text(&m.kind, &pts_user, mm);
            d.set("Measure", measure_dict(mm));
            d.set("Contents", text_obj(&txt));
            if let Some(pm) = params.measure.as_mut() {
                pm.value = txt;
            }
        }
    }
    d.set("PEParams", Object::string_literal(serde_json::to_string(&params)?));
    build_ap(lo, &mut d, gn)?;
    let id = lo.add_object(d);
    let page_d = get_dict_mut(lo, page.id)?;
    let mut annots = match page_d.get(b"Annots") {
        Ok(Object::Array(a)) => a.clone(),
        _ => vec![],
    };
    annots.push(Object::Reference(id));
    page_d.set("Annots", Object::Array(annots));
    Ok(id)
}

fn set_link_action(d: &mut Dictionary, m: &AnnotModel, _page: &PageInfo, dest_page_id: Option<ObjectId>) -> Result<()> {
    d.remove(b"A");
    d.remove(b"Dest");
    if let Some(u) = m.uri.as_ref().filter(|u| !u.trim().is_empty()) {
        let mut a = Dictionary::new();
        a.set("S", name("URI"));
        a.set("URI", Object::string_literal(u.trim()));
        d.set("A", a);
    } else if let Some(pid) = dest_page_id {
        d.set("Dest", Object::Array(vec![Object::Reference(pid), name("XYZ"), Object::Null, Object::Null, Object::Null]));
    }
    Ok(())
}

/// Resolve link destination pages after creation (needs page ids).
pub fn set_link_dest(lo: &mut Document, annot: ObjectId, dest_page: ObjectId) -> Result<()> {
    let d = get_dict_mut(lo, annot)?;
    d.remove(b"A");
    d.set("Dest", Object::Array(vec![Object::Reference(dest_page), name("XYZ"), Object::Null, Object::Null, Object::Null]));
    Ok(())
}

fn bs(w: f32, dash: bool) -> Dictionary {
    let mut d = Dictionary::new();
    d.set("Type", name("Border"));
    d.set("W", Object::Real(round3(w)));
    if dash {
        d.set("S", name("D"));
        d.set("D", Object::Array(vec![Object::Real(3.0), Object::Real(2.0)]));
    } else {
        d.set("S", name("S"));
    }
    d
}

fn arrow_name(s: &str) -> &str {
    match s {
        "OpenArrow" | "ClosedArrow" | "Circle" | "Square" | "Diamond" | "Butt" | "Slash" | "ROpenArrow" | "RClosedArrow" => s,
        _ => "None",
    }
}

fn callout_attach(bu: [f32; 4], knee: [f32; 2]) -> [f32; 2] {
    let cands = [
        [(bu[0] + bu[2]) / 2.0, bu[1]],
        [(bu[0] + bu[2]) / 2.0, bu[3]],
        [bu[0], (bu[1] + bu[3]) / 2.0],
        [bu[2], (bu[1] + bu[3]) / 2.0],
    ];
    *cands
        .iter()
        .min_by(|a, b| {
            let da = (a[0] - knee[0]).powi(2) + (a[1] - knee[1]).powi(2);
            let db = (b[0] - knee[0]).powi(2) + (b[1] - knee[1]).powi(2);
            da.partial_cmp(&db).unwrap()
        })
        .unwrap()
}

pub fn embed_file(lo: &mut Document, fname: &str, bytes: &[u8]) -> ObjectId {
    let mut p = Dictionary::new();
    p.set("Size", bytes.len() as i64);
    p.set("ModDate", text_obj(&pdf_date_now()));
    let mut ed = Dictionary::new();
    ed.set("Type", name("EmbeddedFile"));
    ed.set("Params", p);
    let ef_id = lo.add_object(flate_stream(ed, bytes));
    let mut ef = Dictionary::new();
    ef.set("F", ef_id);
    ef.set("UF", ef_id);
    let mut fs = Dictionary::new();
    fs.set("Type", name("Filespec"));
    fs.set("F", text_obj(fname));
    fs.set("UF", text_obj(fname));
    fs.set("EF", ef);
    lo.add_object(fs)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

pub fn page_annot_ids(lo: &Document, page_id: ObjectId) -> Vec<ObjectId> {
    match get_dict(lo, page_id).ok().and_then(|d| d.get(b"Annots").ok()) {
        Some(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
        Some(Object::Reference(r)) => match lo.get_object(*r) {
            Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
            _ => vec![],
        },
        _ => vec![],
    }
}

fn params_of(lo: &Document, d: &Dictionary) -> Option<AnnotModel> {
    let s = dict_get(lo, d, b"PEParams")?.as_str().ok()?;
    serde_json::from_slice(s).ok()
}

/// Model (style fields) from standard keys, merged with stored params.
fn model_from_dict(lo: &Document, d: &Dictionary) -> AnnotModel {
    let st = get_name(lo, d, b"Subtype").unwrap_or_default();
    let it = get_name(lo, d, b"IT");
    let mut m = params_of(lo, d).unwrap_or_default();
    m.kind = if m.kind.is_empty() || m.kind == "area" && st != "Highlight" { kind_from_subtype(&st, it.as_deref()) } else { m.kind.clone() };
    if let Some(c) = get_floats(lo, d, b"C") {
        if !c.is_empty() {
            m.color = color_to_hex(&c);
        }
    }
    if let Some(c) = get_floats(lo, d, b"IC") {
        if !c.is_empty() {
            m.fill = Some(color_to_hex(&c));
        }
    }
    m.opacity = get_num(lo, d, b"CA").unwrap_or(1.0);
    if let Some(bsd) = dict_get(lo, d, b"BS").and_then(|o| o.as_dict().ok()) {
        if let Some(w) = get_num(lo, bsd, b"W") {
            m.width = w;
        }
        m.dash = get_name(lo, bsd, b"S").as_deref() == Some("D");
    } else if let Some(b) = get_floats(lo, d, b"Border") {
        if b.len() >= 3 {
            m.width = b[2];
        }
    }
    if let Some(c) = dict_get(lo, d, b"Contents").and_then(|o| obj_text(lo, o)) {
        if st == "FreeText" {
            m.text = c.clone();
        }
        m.contents = c;
    }
    if let Some(t) = dict_get(lo, d, b"T").and_then(|o| obj_text(lo, o)) {
        m.author = t;
    }
    if let Some(Object::Array(le)) = dict_get(lo, d, b"LE") {
        if le.len() == 2 {
            m.start_arrow = le[0].as_name().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
            m.end_arrow = le[1].as_name().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
        }
    }
    if st == "Link" {
        if let Some(a) = dict_get(lo, d, b"A").and_then(|o| o.as_dict().ok()) {
            if let Some(u) = dict_get(lo, a, b"URI").and_then(|o| obj_text(lo, o)) {
                m.uri = Some(u);
            }
        }
    }
    m
}

fn geometry_user(lo: &Document, d: &Dictionary) -> (Option<[f32; 4]>, Vec<f32>, Vec<Vec<f32>>, Vec<f32>) {
    let rect = get_rect(lo, d, b"Rect");
    let quads = get_floats(lo, d, b"QuadPoints").unwrap_or_default();
    let ink: Vec<Vec<f32>> = match dict_get(lo, d, b"InkList") {
        Some(Object::Array(a)) => a.iter().map(|p| deref(lo, p).as_array().map(|v| v.iter().map(|o| deref(lo, o).as_float().unwrap_or(0.0)).collect()).unwrap_or_default()).collect(),
        _ => vec![],
    };
    let pts = get_floats(lo, d, b"L").or_else(|| get_floats(lo, d, b"Vertices")).or_else(|| get_floats(lo, d, b"CL")).unwrap_or_default();
    (rect, quads, ink, pts)
}

pub fn can_regen(lo: &Document, d: &Dictionary) -> bool {
    if d.has(b"PEParams") {
        return true;
    }
    matches!(get_name(lo, d, b"Subtype").as_deref(), Some("Highlight" | "Underline" | "StrikeOut" | "Squiggly" | "Ink" | "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" | "Caret" | "Text"))
}

pub fn list(lo: &Document, page_id: ObjectId, gv: &PageGeom) -> Vec<AnnotInfo> {
    let mut out = Vec::new();
    for id in page_annot_ids(lo, page_id) {
        let Ok(d) = get_dict(lo, id) else { continue };
        let st = get_name(lo, d, b"Subtype").unwrap_or_default();
        if matches!(st.as_str(), "Popup" | "Widget" | "PrinterMark" | "TrapNet") {
            continue;
        }
        let mut m = model_from_dict(lo, d);
        let (rect, quads, ink, pts) = geometry_user(lo, d);
        if let Some(r) = rect {
            m.rect = gv.rect_to_display(r);
        }
        if let (Some(bu), "freetext") = (m.box_user, m.kind.as_str()) {
            m.rect = gv.rect_to_display(bu);
        }
        m.rects = quads
            .chunks(8)
            .filter(|c| c.len() == 8)
            .map(|c| {
                let p: Vec<[f32; 2]> = c.chunks(2).map(|x| gv.pt_to_display([x[0], x[1]])).collect();
                bbox_pts(&p)
            })
            .collect();
        m.paths = ink.iter().map(|p| p.chunks(2).filter(|c| c.len() == 2).map(|c| gv.pt_to_display([c[0], c[1]])).collect()).collect();
        m.points = pts.chunks(2).filter(|c| c.len() == 2).map(|c| gv.pt_to_display([c[0], c[1]])).collect();
        let flags = get_num(lo, d, b"F").unwrap_or(0.0) as i64;
        out.push(AnnotInfo {
            id: id_str(id),
            subtype: st,
            editable: can_regen(lo, d),
            modified: dict_get(lo, d, b"M").and_then(|o| obj_text(lo, o)).unwrap_or_default(),
            hidden: flags & 2 != 0,
            model: m,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Editing
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct AnnotPatch {
    pub dx: f32,
    pub dy: f32,
    /// new display rect (resize)
    pub rect: Option<[f32; 4]>,
    /// new display points (line/polygon/callout endpoints)
    pub points: Option<Vec<[f32; 2]>>,
    /// style / text changes
    pub model: Option<AnnotModel>,
}

fn map_points(v: &[f32], f: &dyn Fn(f32, f32) -> (f32, f32)) -> Vec<f32> {
    v.chunks(2)
        .flat_map(|c| {
            if c.len() < 2 {
                return vec![];
            }
            let (x, y) = f(c[0], c[1]);
            vec![x, y]
        })
        .collect()
}

pub fn update(lo: &mut Document, annot: ObjectId, gv: &PageGeom, gn: &PageGeom, patch: &AnnotPatch) -> Result<()> {
    let d = get_dict(lo, annot)?.clone();
    let mut d = d;
    let regen = can_regen(lo, &d);
    let mut params = params_of(lo, &d);
    let st = get_name(lo, &d, b"Subtype").unwrap_or_default();
    // --- geometry transform ---
    let transform: Option<Box<dyn Fn(f32, f32) -> (f32, f32)>> = if patch.dx != 0.0 || patch.dy != 0.0 {
        let (ux, uy) = gv.vec_to_user(patch.dx, patch.dy);
        Some(Box::new(move |x, y| (x + ux, y + uy)))
    } else if let Some(nr) = patch.rect {
        // map the current main rect onto the new one (display space)
        let main_user = params.as_ref().and_then(|p| p.box_user).filter(|_| st == "FreeText").or_else(|| get_rect(lo, &d, b"Rect")).ok_or_else(|| anyhow!("주석 영역이 없음"))?;
        let or = gv.rect_to_display(main_user);
        let sx = (nr[2] - nr[0]) / (or[2] - or[0]).max(0.01);
        let sy = (nr[3] - nr[1]) / (or[3] - or[1]).max(0.01);
        let gv2 = *gv;
        Some(Box::new(move |x, y| {
            let (u, v) = gv2.to_display(x, y);
            let nu = nr[0] + (u - or[0]) * sx;
            let nv = nr[1] + (v - or[1]) * sy;
            gv2.to_user(nu, nv)
        }))
    } else {
        None
    };
    if let Some(f) = &transform {
        let is_resize = patch.rect.is_some();
        if st == "FreeText" && is_resize {
            // resizing a text box changes only the box, not the callout tip
            if let Some(p) = params.as_mut() {
                if let Some(bu) = p.box_user {
                    let a = f(bu[0], bu[1]);
                    let b = f(bu[2], bu[3]);
                    p.box_user = Some(norm_rect([a.0, a.1, b.0, b.1]));
                }
            }
        } else {
            if let Some(r) = get_rect(lo, &d, b"Rect") {
                let a = f(r[0], r[1]);
                let b = f(r[2], r[3]);
                d.set("Rect", rect_obj(norm_rect([a.0, a.1, b.0, b.1])));
            }
            for key in [&b"QuadPoints"[..], b"L", b"Vertices", b"CL"] {
                if let Some(v) = get_floats(lo, &d, key) {
                    d.set(key.to_vec(), floats_obj(&map_points(&v, f.as_ref())));
                }
            }
            let (_, _, ink, _) = geometry_user(lo, &d);
            if !ink.is_empty() {
                d.set("InkList", Object::Array(ink.iter().map(|p| floats_obj(&map_points(p, f.as_ref()))).collect()));
            }
            if let Some(p) = params.as_mut() {
                if let Some(bu) = p.box_user {
                    let a = f(bu[0], bu[1]);
                    let b = f(bu[2], bu[3]);
                    p.box_user = Some(norm_rect([a.0, a.1, b.0, b.1]));
                }
            }
        }
    }
    if let Some(pts) = &patch.points {
        let u: Vec<f32> = pts.iter().flat_map(|p| {
            let q = gv.pt_to_user(*p);
            [q[0], q[1]]
        }).collect();
        if st == "FreeText" {
            if u.len() >= 4 {
                let bu = params.as_ref().and_then(|p| p.box_user).unwrap_or([0.0; 4]);
                let attach = callout_attach(bu, [u[2], u[3]]);
                d.set("CL", floats_obj(&[u[0], u[1], u[2], u[3], attach[0], attach[1]]));
            }
        } else if d.has(b"L") {
            d.set("L", floats_obj(&u[..4.min(u.len())]));
        } else if d.has(b"Vertices") {
            d.set("Vertices", floats_obj(&u));
        }
    }
    // --- style changes ---
    if let Some(m) = &patch.model {
        let p = params.get_or_insert_with(|| {
            let mut x = model_from_dict(lo, &d);
            x.rect = [0.0; 4];
            x.rects.clear();
            x.paths.clear();
            x.points.clear();
            x
        });
        let keep_box = p.box_user;
        let keep_file = p.file_name.clone();
        let kind = p.kind.clone();
        *p = AnnotModel { rect: [0.0; 4], rects: vec![], paths: vec![], points: vec![], box_user: keep_box, file_name: keep_file, file_path: None, kind, ..m.clone() };
        if st != "Link" {
            d.set("C", color_obj(&m.color));
            if m.opacity < 0.999 {
                d.set("CA", Object::Real(m.opacity.clamp(0.05, 1.0)));
            } else {
                d.remove(b"CA");
            }
        } else {
            d.set("C", color_obj(&m.color));
            d.set("Border", Object::Array(vec![0.into(), 0.into(), Object::Real(if m.border { m.width } else { 0.0 })]));
            let dummy = PageInfo { id: (0, 0), media: [0.0; 4], crop: [0.0; 4], rot: 0, label: String::new() };
            if m.uri.is_some() {
                set_link_action(&mut d, m, &dummy, None)?;
            }
        }
        match &m.fill {
            Some(f) => d.set("IC", color_obj(f)),
            None => {
                d.remove(b"IC");
            }
        }
        if d.has(b"BS") || matches!(st.as_str(), "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" | "Ink" | "FreeText") {
            d.set("BS", bs(if p.variant == "typewriter" { 0.0 } else { m.width }, m.dash));
        }
        if d.has(b"LE") && st != "FreeText" {
            d.set("LE", Object::Array(vec![name(arrow_name(&m.start_arrow)), name(arrow_name(&m.end_arrow))]));
        }
        if st == "FreeText" {
            d.set("Contents", text_obj(&m.text));
        } else if !m.contents.is_empty() {
            d.set("Contents", text_obj(&m.contents));
        } else if !matches!(st.as_str(), "FileAttachment") {
            d.remove(b"Contents");
        }
        if !m.author.is_empty() {
            d.set("T", text_obj(&m.author));
        }
    }
    // FreeText: typewriter boxes grow with their text
    if st == "FreeText" {
        if let Some(p) = params.as_mut() {
            if p.variant == "typewriter" {
                if let Some(bu) = p.box_user {
                    let st = p.style.clone().unwrap_or_default();
                    let mut fs = FontSet::new();
                    let f = fs.style_font(&st)?;
                    let (_, w, h) = measure_block(&mut fs, f, &p.text, &st, None);
                    let disp = gn.rect_to_display(bu);
                    let nd = [disp[0], disp[1], disp[0] + w.max(st.size) + 6.0, disp[1] + h.max(st.size) + 6.0];
                    p.box_user = Some(gn.rect_to_user(nd));
                }
            }
            if let Some(bu) = p.box_user {
                let mut r = bu;
                if let Some(cl) = get_floats(lo, &d, b"CL") {
                    if cl.len() >= 4 {
                        let attach = callout_attach(bu, [cl[2], cl[3]]);
                        d.set("CL", floats_obj(&[cl[0], cl[1], cl[2], cl[3], attach[0], attach[1]]));
                        r = union(r, bbox_pts(&[[cl[0], cl[1]], [cl[2], cl[3]]]));
                    }
                }
                d.set("Rect", rect_obj(grow(r, p.width + 6.0)));
            }
        }
    }
    // Recompute measurement text
    if let Some(p) = params.as_mut() {
        if let Some(mm) = p.measure.clone() {
            if matches!(p.kind.as_str(), "distance" | "perimeter" | "area_measure") {
                let v = get_floats(lo, &d, b"L").or_else(|| get_floats(lo, &d, b"Vertices")).unwrap_or_default();
                let pts: Vec<[f32; 2]> = v.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0], c[1]]).collect();
                let txt = measure_text(&p.kind, &pts, &mm);
                d.set("Contents", text_obj(&txt));
                d.set("Measure", measure_dict(&mm));
                if let Some(pm) = p.measure.as_mut() {
                    pm.value = txt;
                }
                let r = grow(bbox_pts(&pts), p.width * 4.0 + 34.0);
                d.set("Rect", rect_obj(r));
            }
        }
        // Lines/polygons: keep Rect around the geometry
        if matches!(st.as_str(), "Line" | "Polygon" | "PolyLine" | "Ink") && p.measure.is_none() {
            let (_, _, ink, pts) = geometry_user(lo, &d);
            let mut all: Vec<[f32; 2]> = pts.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0], c[1]]).collect();
            for path in &ink {
                all.extend(path.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0], c[1]]));
            }
            if !all.is_empty() {
                d.set("Rect", rect_obj(grow(bbox_pts(&all), p.width * 4.0 + 8.0)));
            }
        }
    }
    if let Some(p) = &params {
        d.set("PEParams", Object::string_literal(serde_json::to_string(p)?));
    }
    d.set("M", text_obj(&pdf_date_now()));
    if regen || params.is_some() {
        build_ap(lo, &mut d, gn)?;
    }
    lo.objects.insert(annot, Object::Dictionary(d));
    Ok(())
}

pub fn delete(lo: &mut Document, page_id: ObjectId, ids: &[ObjectId]) -> Result<()> {
    let mut remove: Vec<ObjectId> = ids.to_vec();
    for id in ids {
        if let Ok(d) = get_dict(lo, *id) {
            if let Ok(Object::Reference(p)) = d.get(b"Popup") {
                remove.push(*p);
            }
        }
    }
    let page = get_dict_mut(lo, page_id)?;
    if let Ok(Object::Array(a)) = page.get(b"Annots") {
        let na: Vec<Object> = a.iter().filter(|o| o.as_reference().map(|r| !remove.contains(&r)).unwrap_or(true)).cloned().collect();
        page.set("Annots", Object::Array(na));
    }
    Ok(())
}

/// Erase parts of ink strokes near the eraser path. Returns true when something changed.
pub fn erase_ink(lo: &mut Document, page_id: ObjectId, gv: &PageGeom, gn: &PageGeom, eraser: &[[f32; 2]], radius: f32) -> Result<bool> {
    let er: Vec<[f32; 2]> = eraser.iter().map(|p| gv.pt_to_user(*p)).collect();
    let r2 = radius * radius;
    let near = |x: f32, y: f32| -> bool {
        if er.len() == 1 {
            return (x - er[0][0]).powi(2) + (y - er[0][1]).powi(2) <= r2;
        }
        er.windows(2).any(|w| seg_dist2([x, y], w[0], w[1]) <= r2)
    };
    let mut changed = false;
    let mut to_delete = Vec::new();
    for id in page_annot_ids(lo, page_id) {
        let Ok(d) = get_dict(lo, id) else { continue };
        if get_name(lo, d, b"Subtype").as_deref() != Some("Ink") {
            continue;
        }
        let (_, _, ink, _) = geometry_user(lo, d);
        let mut new_paths: Vec<Vec<f32>> = Vec::new();
        let mut touched = false;
        for p in &ink {
            let mut cur: Vec<f32> = Vec::new();
            for c in p.chunks(2).filter(|c| c.len() == 2) {
                if near(c[0], c[1]) {
                    touched = true;
                    if cur.len() >= 4 {
                        new_paths.push(std::mem::take(&mut cur));
                    } else {
                        cur.clear();
                    }
                } else {
                    cur.extend_from_slice(c);
                }
            }
            if cur.len() >= 4 {
                new_paths.push(cur);
            }
        }
        if !touched {
            continue;
        }
        changed = true;
        if new_paths.is_empty() {
            to_delete.push(id);
            continue;
        }
        let mut d = d.clone();
        let w = get_dict(lo, id).ok().and_then(|dd| dict_get(lo, dd, b"BS")).and_then(|o| o.as_dict().ok()).and_then(|b| get_num(lo, b, b"W")).unwrap_or(1.0);
        let all: Vec<[f32; 2]> = new_paths.iter().flat_map(|p| p.chunks(2).map(|c| [c[0], c[1]]).collect::<Vec<_>>()).collect();
        d.set("InkList", Object::Array(new_paths.iter().map(|p| floats_obj(p)).collect()));
        d.set("Rect", rect_obj(grow(bbox_pts(&all), w / 2.0 + 2.0)));
        d.set("M", text_obj(&pdf_date_now()));
        build_ap(lo, &mut d, gn)?;
        lo.objects.insert(id, Object::Dictionary(d));
    }
    if !to_delete.is_empty() {
        delete(lo, page_id, &to_delete)?;
    }
    Ok(changed)
}

fn seg_dist2(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = vx * vx + vy * vy;
    let t = if l2 < 1e-9 { 0.0 } else { (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / l2).clamp(0.0, 1.0) };
    let (cx, cy) = (a[0] + t * vx, a[1] + t * vy);
    (p[0] - cx).powi(2) + (p[1] - cy).powi(2)
}

/// Set /Contents (memo) for annotations that have none. `texts` provides the marked text by annotation id.
pub fn set_memo(lo: &mut Document, annot: ObjectId, text: &str, author: &str) -> Result<bool> {
    let d = get_dict_mut(lo, annot)?;
    let has = d.get(b"Contents").ok().and_then(|o| o.as_str().ok()).map(|s| !s.is_empty()).unwrap_or(false);
    if has {
        return Ok(false);
    }
    d.set("Contents", text_obj(text));
    if !author.is_empty() && !d.has(b"T") {
        d.set("T", text_obj(author));
    }
    Ok(true)
}

/// Extract an embedded file from a FileAttachment annotation.
pub fn attachment_data(lo: &Document, annot: ObjectId) -> Result<(String, Vec<u8>)> {
    let d = get_dict(lo, annot)?;
    let fs = dict_get(lo, d, b"FS").and_then(|o| o.as_dict().ok()).ok_or_else(|| anyhow!("첨부 파일 정보가 없음"))?;
    filespec_data(lo, fs)
}

pub fn filespec_data(lo: &Document, fs: &Dictionary) -> Result<(String, Vec<u8>)> {
    let fname = dict_get(lo, fs, b"UF").or_else(|| dict_get(lo, fs, b"F")).and_then(|o| obj_text(lo, o)).unwrap_or_else(|| "attachment".into());
    let ef = dict_get(lo, fs, b"EF").and_then(|o| o.as_dict().ok()).ok_or_else(|| anyhow!("포함된 파일이 없음"))?;
    let s = dict_get(lo, ef, b"F").or_else(|| dict_get(lo, ef, b"UF")).and_then(|o| o.as_stream().ok()).ok_or_else(|| anyhow!("포함된 파일이 없음"))?;
    let data = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
    Ok((fname, data))
}

#[derive(Serialize, Clone)]
pub struct AttachmentInfo {
    pub name: String,
    pub size: usize,
    /// "doc" (document-level) or "annot:<id>" (file attachment annotation)
    pub source: String,
    pub page: Option<usize>,
}

pub fn list_attachments(lo: &Document, pages: &[PageInfo]) -> Vec<AttachmentInfo> {
    let mut out = Vec::new();
    if let Ok(cat) = lo.catalog() {
        if let Some(names) = dict_get(lo, cat, b"Names").and_then(|o| o.as_dict().ok()) {
            if let Some(ef) = dict_get(lo, names, b"EmbeddedFiles").and_then(|o| o.as_dict().ok()) {
                let mut items = Vec::new();
                collect_name_tree(lo, ef, &mut items, 0);
                for (k, v) in items {
                    if let Object::Dictionary(fs) = deref(lo, &v) {
                        if let Ok((n, data)) = filespec_data(lo, fs) {
                            out.push(AttachmentInfo { name: if n.is_empty() { k } else { n }, size: data.len(), source: "doc".into(), page: None });
                        }
                    }
                }
            }
        }
    }
    for (pi, p) in pages.iter().enumerate() {
        for id in page_annot_ids(lo, p.id) {
            if let Ok(d) = get_dict(lo, id) {
                if get_name(lo, d, b"Subtype").as_deref() == Some("FileAttachment") {
                    if let Ok((n, data)) = attachment_data(lo, id) {
                        out.push(AttachmentInfo { name: n, size: data.len(), source: format!("annot:{}", id_str(id)), page: Some(pi) });
                    }
                }
            }
        }
    }
    out
}

pub fn doc_attachment_data(lo: &Document, wanted: &str) -> Result<(String, Vec<u8>)> {
    let cat = lo.catalog()?;
    let names = dict_get(lo, cat, b"Names").and_then(|o| o.as_dict().ok()).ok_or_else(|| anyhow!("첨부 파일 없음"))?;
    let ef = dict_get(lo, names, b"EmbeddedFiles").and_then(|o| o.as_dict().ok()).ok_or_else(|| anyhow!("첨부 파일 없음"))?;
    let mut items = Vec::new();
    collect_name_tree(lo, ef, &mut items, 0);
    for (k, v) in items {
        if let Object::Dictionary(fs) = deref(lo, &v) {
            if let Ok((n, data)) = filespec_data(lo, fs) {
                if n == wanted || k == wanted {
                    return Ok((n, data));
                }
            }
        }
    }
    bail!("첨부 파일을 찾을 수 없음: {wanted}")
}

fn collect_name_tree(lo: &Document, node: &Dictionary, out: &mut Vec<(String, Object)>, depth: u32) {
    if depth > 20 {
        return;
    }
    if let Some(Object::Array(names)) = dict_get(lo, node, b"Names") {
        for pair in names.chunks(2) {
            if pair.len() == 2 {
                let k = obj_text(lo, &pair[0]).unwrap_or_default();
                out.push((k, pair[1].clone()));
            }
        }
    }
    if let Some(Object::Array(kids)) = dict_get(lo, node, b"Kids") {
        for k in kids {
            if let Object::Dictionary(d) = deref(lo, k) {
                collect_name_tree(lo, d, out, depth + 1);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Appearance streams
// ---------------------------------------------------------------------------

fn arrow(c: &mut Content, tip: [f32; 2], from: [f32; 2], style: &str, size: f32, color: [f32; 3]) {
    let (dx, dy) = (tip[0] - from[0], tip[1] - from[1]);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (ux, uy) = (dx / len, dy / len);
    let (px, py) = (-uy, ux);
    let back = [tip[0] - ux * size, tip[1] - uy * size];
    let half = size * 0.5;
    match style.trim_start_matches('R') {
        "OpenArrow" => {
            c.m(back[0] + px * half, back[1] + py * half).l(tip[0], tip[1]).l(back[0] - px * half, back[1] - py * half).stroke();
        }
        "ClosedArrow" => {
            c.fill_color(color);
            c.m(back[0] + px * half, back[1] + py * half).l(tip[0], tip[1]).l(back[0] - px * half, back[1] - py * half).h().fill_stroke();
        }
        "Circle" => {
            let r = size * 0.35;
            c.ellipse(tip[0] - r, tip[1] - r, tip[0] + r, tip[1] + r).stroke();
        }
        "Square" => {
            let r = size * 0.35;
            c.rect(tip[0] - r, tip[1] - r, 2.0 * r, 2.0 * r).stroke();
        }
        "Diamond" => {
            let r = size * 0.4;
            c.m(tip[0] + ux * r, tip[1] + uy * r).l(tip[0] + px * r, tip[1] + py * r).l(tip[0] - ux * r, tip[1] - uy * r).l(tip[0] - px * r, tip[1] - py * r).h().stroke();
        }
        "Butt" => {
            c.m(tip[0] + px * half, tip[1] + py * half).l(tip[0] - px * half, tip[1] - py * half).stroke();
        }
        "Slash" => {
            c.m(tip[0] + (px + ux) * half * 0.7, tip[1] + (py + uy) * half * 0.7).l(tip[0] - (px + ux) * half * 0.7, tip[1] - (py + uy) * half * 0.7).stroke();
        }
        _ => {}
    }
}

/// Draw a text label centered at a user-space point, upright in page orientation.
fn draw_label(c: &mut Content, res: &mut Res, fs: &mut FontSet, gn: &PageGeom, at_user: [f32; 2], text: &str, size: f32, color: [f32; 3]) -> Result<()> {
    let st = TextStyle { size, color: color_to_hex(&color), ..Default::default() };
    let f = fs.style_font(&st)?;
    let (lines, w, h) = measure_block(fs, f, text, &st, None);
    let (u, v) = gn.to_display(at_user[0], at_user[1]);
    let rd = [u - w / 2.0 - 2.0, v - h / 2.0 - 1.0, u + w / 2.0 + 2.0, v + h / 2.0 + 1.0];
    let m = gn.box_matrix(rd);
    c.q().cm(&m);
    let g = res.alpha(0.85, 0.85, false);
    c.gs(&g).fill_color([1.0, 1.0, 1.0]).rect(0.0, 0.0, rd[2] - rd[0], rd[3] - rd[1]).fill();
    c.qq();
    c.q().cm(&m);
    fs.draw_lines(c, f, &lines, &st, 2.0, rd[3] - rd[1] - 1.0, w);
    c.qq();
    Ok(())
}

pub fn build_ap(lo: &mut Document, d: &mut Dictionary, gn: &PageGeom) -> Result<()> {
    let st = get_name(lo, d, b"Subtype").unwrap_or_default();
    let m = model_from_dict(lo, d);
    let rect = get_rect(lo, d, b"Rect").unwrap_or([0.0; 4]);
    let color = parse_color(&m.color).unwrap_or([0.0, 0.0, 0.0]);
    let op = m.opacity.clamp(0.05, 1.0);
    let w = m.width.max(0.0);
    let mut c = Content::new();
    let mut res = Res::default();
    let mut fs = FontSet::new();
    let (_, quads, ink, pts) = geometry_user(lo, d);
    let pts2: Vec<[f32; 2]> = pts.chunks(2).filter(|x| x.len() == 2).map(|x| [x[0], x[1]]).collect();
    let mut rect = rect;
    match st.as_str() {
        "Highlight" => {
            let g = res.alpha(op, op, true);
            c.gs(&g).fill_color(color);
            for q in quads.chunks(8).filter(|q| q.len() == 8) {
                c.m(q[0], q[1]).l(q[2], q[3]).l(q[6], q[7]).l(q[4], q[5]).h().fill();
            }
        }
        "Underline" | "StrikeOut" | "Squiggly" => {
            if op < 0.999 {
                let g = res.alpha(op, op, false);
                c.gs(&g);
            }
            c.stroke_color(color);
            for q in quads.chunks(8).filter(|q| q.len() == 8) {
                let (ul, ll, lr) = ([q[0], q[1]], [q[4], q[5]], [q[6], q[7]]);
                let up = [ul[0] - ll[0], ul[1] - ll[1]];
                let h = (up[0] * up[0] + up[1] * up[1]).sqrt().max(0.1);
                let un = [up[0] / h, up[1] / h];
                let t = (h / 14.0).max(0.6);
                c.line_width(t);
                match st.as_str() {
                    "Underline" => {
                        let o = t * 1.2;
                        c.m(ll[0] + un[0] * o, ll[1] + un[1] * o).l(lr[0] + un[0] * o, lr[1] + un[1] * o).stroke();
                    }
                    "StrikeOut" => {
                        let o = h * 0.42;
                        c.m(ll[0] + un[0] * o, ll[1] + un[1] * o).l(lr[0] + un[0] * o, lr[1] + un[1] * o).stroke();
                    }
                    _ => {
                        let dir = [lr[0] - ll[0], lr[1] - ll[1]];
                        let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt().max(0.1);
                        let dn = [dir[0] / len, dir[1] / len];
                        let period = (h / 4.0).max(2.0);
                        let amp = (h / 14.0).max(0.8);
                        let n = (len / period * 2.0).ceil() as usize;
                        let base = [ll[0] + un[0] * amp, ll[1] + un[1] * amp];
                        c.m(base[0], base[1]);
                        for i in 1..=n {
                            let s = (i as f32 * period / 2.0).min(len);
                            let a = if i % 2 == 1 { amp } else { -amp };
                            c.l(base[0] + dn[0] * s + un[0] * a, base[1] + dn[1] * s + un[1] * a);
                        }
                        c.stroke();
                    }
                }
            }
        }
        "Ink" => {
            if op < 0.999 {
                let g = res.alpha(op, op, false);
                c.gs(&g);
            }
            c.stroke_color(color).line_width(w.max(0.1)).round_caps();
            for p in &ink {
                let pts: Vec<[f32; 2]> = p.chunks(2).filter(|x| x.len() == 2).map(|x| [x[0], x[1]]).collect();
                c.smooth_path(&pts).stroke();
            }
        }
        "Square" | "Circle" => {
            if op < 0.999 {
                let g = res.alpha(op, op, false);
                c.gs(&g);
            }
            let r = [rect[0] + w / 2.0, rect[1] + w / 2.0, rect[2] - w / 2.0, rect[3] - w / 2.0];
            c.stroke_color(color).line_width(w);
            if m.dash {
                c.dash(w * 3.0, w * 2.0);
            }
            if st == "Square" {
                c.rect(r[0], r[1], r[2] - r[0], r[3] - r[1]);
            } else {
                c.ellipse(r[0], r[1], r[2], r[3]);
            }
            match (&m.fill, w > 0.0) {
                (Some(f), true) => {
                    c.fill_color(parse_color(f).unwrap_or([1.0; 3]));
                    c.fill_stroke();
                }
                (Some(f), false) => {
                    c.fill_color(parse_color(f).unwrap_or([1.0; 3]));
                    c.fill();
                }
                _ => {
                    c.stroke();
                }
            }
        }
        "Line" | "PolyLine" | "Polygon" => {
            if pts2.len() < 2 {
                return Ok(());
            }
            c.q();
            if op < 0.999 {
                let g = res.alpha(op, op, false);
                c.gs(&g);
            }
            c.stroke_color(color).line_width(w.max(0.1)).op("1 j");
            if m.dash {
                c.dash(w.max(1.0) * 3.0, w.max(1.0) * 2.0);
            }
            let closed = st == "Polygon";
            if closed {
                if let Some(f) = &m.fill {
                    c.fill_color(parse_color(f).unwrap_or([1.0; 3]));
                    c.polyline(&pts2, true).fill_stroke();
                } else if m.kind == "area_measure" {
                    let g = res.alpha(op, 0.15 * op, false);
                    c.gs(&g).fill_color(color);
                    c.polyline(&pts2, true).fill_stroke();
                } else {
                    c.polyline(&pts2, true).stroke();
                }
            } else {
                c.polyline(&pts2, false).stroke();
            }
            if m.dash {
                c.op("[] 0 d");
            }
            c.qq();
            c.stroke_color(color).line_width(w.max(0.1));
            let asz = (w * 4.0).max(7.0);
            let n = pts2.len();
            if st == "Line" {
                arrow(&mut c, pts2[0], pts2[1], &m.start_arrow, asz, color);
                arrow(&mut c, pts2[n - 1], pts2[n - 2], &m.end_arrow, asz, color);
            }
            if matches!(m.kind.as_str(), "distance" | "perimeter") {
                // end ticks
                let tick = |c: &mut Content, a: [f32; 2], b: [f32; 2]| {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l = (dx * dx + dy * dy).sqrt().max(1e-6);
                    let (px, py) = (-dy / l * 5.0, dx / l * 5.0);
                    c.m(a[0] + px, a[1] + py).l(a[0] - px, a[1] - py).stroke();
                };
                tick(&mut c, pts2[0], pts2[1]);
                tick(&mut c, pts2[n - 1], pts2[n - 2]);
            }
            if let Some(mm) = &m.measure {
                let txt = if mm.value.is_empty() { m.contents.clone() } else { mm.value.clone() };
                let at = match m.kind.as_str() {
                    "distance" => {
                        let mid = [(pts2[0][0] + pts2[1][0]) / 2.0, (pts2[0][1] + pts2[1][1]) / 2.0];
                        let (u, v) = gn.to_display(mid[0], mid[1]);
                        let q = gn.to_user(u, v - 9.0);
                        [q.0, q.1]
                    }
                    "area_measure" => {
                        let n = pts2.len() as f32;
                        [pts2.iter().map(|p| p[0]).sum::<f32>() / n, pts2.iter().map(|p| p[1]).sum::<f32>() / n]
                    }
                    _ => {
                        let l = pts2[n - 1];
                        let (u, v) = gn.to_display(l[0], l[1]);
                        let q = gn.to_user(u, v - 10.0);
                        [q.0, q.1]
                    }
                };
                if !txt.is_empty() {
                    let size = m.style.as_ref().map(|s| s.size).unwrap_or(9.0);
                    draw_label(&mut c, &mut res, &mut fs, gn, at, &txt, size, color)?;
                }
            }
        }
        "FreeText" => {
            let bu = m.box_user.unwrap_or(rect);
            let rd = gn.rect_to_display(bu);
            let (bw, bh) = (rd[2] - rd[0], rd[3] - rd[1]);
            let mtx = gn.box_matrix(rd);
            let st_ = m.style.clone().unwrap_or_default();
            if op < 0.999 {
                let g = res.alpha(op, op, false);
                c.gs(&g);
            }
            // callout leader
            if let Some(cl) = get_floats(lo, d, b"CL") {
                if cl.len() >= 4 {
                    let p: Vec<[f32; 2]> = cl.chunks(2).filter(|x| x.len() == 2).map(|x| [x[0], x[1]]).collect();
                    c.stroke_color(color).line_width(w.max(0.5));
                    c.polyline(&p, false).stroke();
                    arrow(&mut c, p[0], p[1], "OpenArrow", (w * 4.0).max(7.0), color);
                }
            }
            c.q().cm(&mtx);
            if let Some(f) = &m.fill {
                c.fill_color(parse_color(f).unwrap_or([1.0; 3])).rect(0.0, 0.0, bw, bh).fill();
            }
            if m.variant != "typewriter" && w > 0.0 {
                c.stroke_color(color).line_width(w);
                if m.dash {
                    c.dash(w * 3.0, w * 2.0);
                }
                c.rect(w / 2.0, w / 2.0, bw - w, bh - w).stroke();
                if m.dash {
                    c.op("[] 0 d");
                }
            }
            let pad = if m.variant == "typewriter" { 3.0 } else { 4.0 + w };
            c.rect(0.0, 0.0, bw, bh).op("W n");
            let f = fs.style_font(&st_)?;
            let max_w = if m.variant == "typewriter" { None } else { Some((bw - pad * 2.0).max(st_.size)) };
            let (lines, _, _) = measure_block(&mut fs, f, &m.text, &st_, max_w);
            fs.draw_lines(&mut c, f, &lines, &st_, pad, bh - pad, bw - pad * 2.0);
            c.qq();
            rect = union(rect, grow(bu, w + 1.0));
        }
        "Text" => {
            let rd = gn.rect_to_display(rect);
            let s = (rd[2] - rd[0]).min(rd[3] - rd[1]);
            let mtx = gn.box_matrix(rd);
            c.q().cm(&mtx);
            let dark = [color[0] * 0.55, color[1] * 0.55, color[2] * 0.55];
            c.fill_color(color).stroke_color(dark).line_width(1.0);
            c.rounded_rect(1.0, s * 0.28, s - 2.0, s * 0.7, s * 0.12);
            c.fill_stroke();
            c.m(s * 0.22, s * 0.3).l(s * 0.2, s * 0.06).l(s * 0.45, s * 0.3).h().fill_stroke();
            c.stroke_color(dark).line_width(1.0);
            for k in 0..3 {
                let y = s * (0.47 + 0.14 * k as f32);
                c.m(s * 0.2, y).l(s * 0.8, y).stroke();
            }
            c.qq();
        }
        "Caret" => {
            let rd = gn.rect_to_display(rect);
            let (bw, bh) = (rd[2] - rd[0], rd[3] - rd[1]);
            let mtx = gn.box_matrix(rd);
            c.q().cm(&mtx).fill_color(color);
            c.m(0.0, 0.0).c(bw * 0.3, bh * 0.1, bw * 0.45, bh * 0.6, bw * 0.5, bh).c(bw * 0.55, bh * 0.6, bw * 0.7, bh * 0.1, bw, 0.0).h().fill();
            c.qq();
        }
        "FileAttachment" => {
            let rd = gn.rect_to_display(rect);
            let (bw, bh) = (rd[2] - rd[0], rd[3] - rd[1]);
            let mtx = gn.box_matrix(rd);
            c.q().cm(&mtx).stroke_color(color).line_width(1.6).round_caps();
            let x = |v: f32| v * bw / 16.0;
            let y = |v: f32| v * bh / 22.0;
            c.m(x(5.0), y(15.0)).l(x(5.0), y(5.0)).c(x(5.0), y(1.5), x(11.0), y(1.5), x(11.0), y(5.0)).l(x(11.0), y(17.0));
            c.c(x(11.0), y(21.0), x(7.0), y(21.0), x(7.0), y(17.0)).l(x(7.0), y(7.0)).stroke();
            c.qq();
        }
        "Stamp" => {
            if let Some(sm) = &m.stamp {
                let rd = gn.rect_to_display(rect);
                let (bw, bh) = (rd[2] - rd[0], rd[3] - rd[1]);
                let mtx = gn.box_matrix(rd);
                let scol = parse_color(&sm.color).unwrap_or(color);
                if op < 0.999 {
                    let g = res.alpha(op, op, false);
                    c.gs(&g);
                }
                c.q().cm(&mtx);
                draw_stamp(lo, d, &mut c, &mut res, &mut fs, sm, bw, bh, scol)?;
                c.qq();
            } else {
                return Ok(()); // foreign stamp: keep its appearance
            }
        }
        "Link" => {
            let label = m.text.trim();
            let border = m.border && w > 0.0;
            if !border && label.is_empty() {
                d.remove(b"AP");
                return Ok(());
            }
            let rd = gn.rect_to_display(rect);
            let (bw, bh) = (rd[2] - rd[0], rd[3] - rd[1]);
            c.q().cm(&gn.box_matrix(rd));
            if border {
                c.stroke_color(color).line_width(w);
                if m.dash {
                    c.dash(3.0, 2.0);
                }
                c.rect(w / 2.0, w / 2.0, bw - w, bh - w).stroke();
                if m.dash {
                    c.op("[] 0 d");
                }
            }
            if !label.is_empty() {
                // visible link text (default black), vertically centred in the box
                let st_ = m.style.clone().unwrap_or_else(|| TextStyle { color: "#000000".into(), ..Default::default() });
                let pad = 2.0 + if border { w } else { 0.0 };
                c.rect(0.0, 0.0, bw, bh).op("W n");
                let f = fs.style_font(&st_)?;
                let (lines, _, block_h) = measure_block(&mut fs, f, label, &st_, Some((bw - pad * 2.0).max(st_.size)));
                let top = ((bh + block_h) / 2.0).min(bh - pad).max(block_h.min(bh));
                fs.draw_lines(&mut c, f, &lines, &st_, pad, top, bw - pad * 2.0);
            }
            c.qq();
        }
        _ => return Ok(()),
    }
    let fonts = fs.write_all(lo)?;
    res.fonts.extend(fonts);
    d.set("Rect", rect_obj(rect));
    let form = add_form(lo, rect, &c, &res, None, None);
    let mut ap = Dictionary::new();
    ap.set("N", form);
    d.set("AP", ap);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_stamp(lo: &mut Document, d: &Dictionary, c: &mut Content, res: &mut Res, fs: &mut FontSet, sm: &StampModel, bw: f32, bh: f32, col: [f32; 3]) -> Result<()> {
    match sm.kind.as_str() {
        "image" => {
            let img = d.get(b"PEImage").ok().and_then(|o| o.as_reference().ok());
            if let Some(img) = img {
                let (iw, ih) = crate::images::image_object_size(lo, img).unwrap_or((bw, bh));
                let s = (bw / iw).min(bh / ih);
                let (w, h) = (iw * s, ih * s);
                res.xobjects.push(("Im0".into(), img));
                c.q().cm(&[w, 0.0, 0.0, h, (bw - w) / 2.0, (bh - h) / 2.0]).do_xobject("Im0").qq();
            }
            Ok(())
        }
        "drawn" => {
            let lw = if sm.stroke > 0.0 { sm.stroke } else { (bh / 30.0).max(1.0) };
            c.stroke_color(col).line_width(lw).round_caps();
            for p in &sm.paths {
                let pts: Vec<[f32; 2]> = p.iter().map(|q| [q[0] * bw, (1.0 - q[1]) * bh]).collect();
                c.smooth_path(&pts).stroke();
            }
            Ok(())
        }
        "typed" => {
            let mut st = sm.style.clone().unwrap_or_default();
            st.color = color_to_hex(&col);
            st.align = "center".into();
            let f = fs.style_font(&st)?;
            let em = fs.measure(f, &sm.text).max(1.0);
            st.size = (bh * 0.7).min(bw * 0.92 / em * 1000.0).max(4.0);
            let (lines, _, h) = measure_block(fs, f, &sm.text, &st, None);
            fs.draw_lines(c, f, &lines, &st, 0.0, (bh + h) / 2.0, bw);
            Ok(())
        }
        _ => {
            // standard | dynamic | seal: border + text
            let lw = (bh.min(bw) / 18.0).clamp(1.2, 4.0);
            c.stroke_color(col).line_width(lw);
            let inset = lw / 2.0 + 0.5;
            match sm.shape.as_str() {
                "circle" | "ellipse" => {
                    c.ellipse(inset, inset, bw - inset, bh - inset).stroke();
                    if sm.kind == "seal" {
                        c.line_width(lw * 0.4);
                        let i2 = inset + lw * 1.6;
                        c.ellipse(i2, i2, bw - i2, bh - i2).stroke();
                    }
                }
                "none" => {}
                "rect" => {
                    c.rect(inset, inset, bw - 2.0 * inset, bh - 2.0 * inset).stroke();
                }
                _ => {
                    c.rounded_rect(inset, inset, bw - 2.0 * inset, bh - 2.0 * inset, bh * 0.18).stroke();
                    if sm.kind != "dynamic" {
                        c.line_width(lw * 0.35);
                        let i2 = inset + lw * 1.4;
                        c.rounded_rect(i2, i2, bw - 2.0 * i2, bh - 2.0 * i2, bh * 0.14).stroke();
                    }
                }
            }
            let mut st = sm.style.clone().unwrap_or(TextStyle { bold: true, ..Default::default() });
            st.color = color_to_hex(&col);
            st.align = "center".into();
            st.line_height = 1.1;
            let f = fs.style_font(&st)?;
            let has_sub = !sm.sub.trim().is_empty();
            let main_h = if has_sub { bh * 0.40 } else { bh * 0.58 };
            let lines_txt: Vec<&str> = sm.text.split('\n').collect();
            let widest = lines_txt.iter().map(|l| fs.measure(f, l)).fold(1.0f32, f32::max);
            let avail_w = if matches!(sm.shape.as_str(), "circle" | "ellipse") { bw * 0.66 } else { bw * 0.86 };
            st.size = (main_h / lines_txt.len() as f32 / 1.1).min(avail_w / widest * 1000.0).max(4.0);
            let (lines, _, h) = measure_block(fs, f, &sm.text, &st, None);
            let sub_size = (st.size * 0.40).max(4.0);
            let total = h + if has_sub { sub_size * 1.4 } else { 0.0 };
            let top = (bh + total) / 2.0;
            fs.draw_lines(c, f, &lines, &st, 0.0, top, bw);
            if has_sub {
                let sst = TextStyle { size: sub_size, bold: false, ..st.clone() };
                let sf = fs.style_font(&sst)?;
                let sw = fs.measure(sf, &sm.sub).max(1.0);
                let sst = TextStyle { size: sub_size.min(avail_w / sw * 1000.0), ..sst };
                let (sl, _, _) = measure_block(fs, sf, &sm.sub, &sst, None);
                fs.draw_lines(c, sf, &sl, &sst, 0.0, top - h - sub_size * 0.15, bw);
            }
            Ok(())
        }
    }
}

pub fn _unused(_: Stream) {}
