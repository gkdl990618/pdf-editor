//! PDF forms (AcroForm): list the fields of a page, fill them in (with appearance streams in an
//! embedded font, so Korean text shows everywhere) and create simple text fields and check boxes.

use crate::annots::{id_str, page_annot_ids, parse_id};
use crate::content::{add_form, Content, Res};
use crate::doc::PageInfo;
use crate::fonts::{measure_block, FontSet, TextStyle};
use crate::geom::PageGeom;
use crate::util::*;
use anyhow::{anyhow, bail, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone, Debug)]
pub struct FieldInfo {
    /// widget annotation id
    pub id: String,
    /// fully qualified field name
    pub name: String,
    /// text | checkbox | radio | combo | list | button | signature
    pub kind: String,
    pub value: String,
    /// export value of this widget (check boxes, radio buttons)
    pub on_value: String,
    pub checked: bool,
    pub options: Vec<String>,
    /// display rect
    pub rect: [f32; 4],
    pub multiline: bool,
    pub readonly: bool,
    pub max_len: u32,
    pub font_size: f32,
}

const FF_READONLY: i64 = 1;
const FF_MULTILINE: i64 = 1 << 12;
const FF_PASSWORD: i64 = 1 << 13;
const FF_RADIO: i64 = 1 << 15;
const FF_PUSHBUTTON: i64 = 1 << 16;
const FF_COMBO: i64 = 1 << 17;

/// Field dictionaries from the widget up to the root (the widget itself first).
fn chain(lo: &Document, widget: ObjectId) -> Vec<ObjectId> {
    let mut v = vec![widget];
    let mut cur = widget;
    for _ in 0..32 {
        let Ok(d) = get_dict(lo, cur) else { break };
        match d.get(b"Parent").ok().and_then(|o| o.as_reference().ok()) {
            Some(p) if !v.contains(&p) => {
                v.push(p);
                cur = p;
            }
            _ => break,
        }
    }
    v
}

/// Inherited attribute along the field chain.
fn inherited<'a>(lo: &'a Document, ch: &[ObjectId], key: &[u8]) -> Option<&'a Object> {
    for id in ch {
        if let Ok(d) = get_dict(lo, *id) {
            if let Ok(o) = d.get(key) {
                return Some(deref(lo, o));
            }
        }
    }
    None
}

/// The dictionary holding the field value (the first in the chain with /T).
fn field_id(lo: &Document, ch: &[ObjectId]) -> ObjectId {
    ch.iter().copied().find(|id| get_dict(lo, *id).map(|d| d.has(b"T")).unwrap_or(false)).unwrap_or(ch[0])
}

fn full_name(lo: &Document, ch: &[ObjectId]) -> String {
    let mut parts: Vec<String> = ch.iter().rev().filter_map(|id| get_dict(lo, *id).ok().and_then(|d| d.get(b"T").ok()).and_then(|o| obj_text(lo, o))).collect();
    parts.retain(|p| !p.is_empty());
    parts.join(".")
}

fn on_state(lo: &Document, w: &Dictionary) -> Option<String> {
    let ap = dict_get(lo, w, b"AP")?.as_dict().ok()?;
    let n = deref(lo, ap.get(b"N").ok()?).as_dict().ok()?;
    n.iter().map(|(k, _)| String::from_utf8_lossy(k).into_owned()).find(|k| k != "Off")
}

fn name_value(lo: &Document, o: Option<&Object>) -> String {
    match o {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Some(o) => obj_text(lo, o).unwrap_or_default(),
        None => String::new(),
    }
}

fn options(lo: &Document, o: Option<&Object>) -> Vec<String> {
    let Some(Object::Array(a)) = o else { return Vec::new() };
    a.iter()
        .filter_map(|it| match deref(lo, it) {
            Object::Array(pair) if !pair.is_empty() => obj_text(lo, pair.get(1).unwrap_or(&pair[0])),
            other => obj_text(lo, other),
        })
        .collect()
}

fn da_size(lo: &Document, ch: &[ObjectId]) -> f32 {
    let da = inherited(lo, ch, b"DA").and_then(|o| obj_text(lo, o)).unwrap_or_default();
    let toks: Vec<&str> = da.split_whitespace().collect();
    toks.iter().position(|t| *t == "Tf").and_then(|i| if i > 0 { toks[i - 1].parse::<f32>().ok() } else { None }).unwrap_or(0.0)
}

pub fn page_fields(lo: &Document, page_id: ObjectId, gv: &PageGeom) -> Vec<FieldInfo> {
    let mut out = Vec::new();
    for wid in page_annot_ids(lo, page_id) {
        let Ok(w) = get_dict(lo, wid) else { continue };
        if get_name(lo, w, b"Subtype").as_deref() != Some("Widget") {
            continue;
        }
        let Some(rect) = get_rect(lo, w, b"Rect") else { continue };
        let ch = chain(lo, wid);
        let ft = inherited(lo, &ch, b"FT").and_then(|o| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
        let ff = inherited(lo, &ch, b"Ff").and_then(|o| o.as_i64().ok()).unwrap_or(0);
        let fid = field_id(lo, &ch);
        let v = get_dict(lo, fid).ok().and_then(|d| d.get(b"V").ok()).map(|o| deref(lo, o));
        let kind = match ft.as_str() {
            "Tx" => "text",
            "Btn" if ff & FF_PUSHBUTTON != 0 => "button",
            "Btn" if ff & FF_RADIO != 0 => "radio",
            "Btn" => "checkbox",
            "Ch" if ff & FF_COMBO != 0 => "combo",
            "Ch" => "list",
            "Sig" => "signature",
            _ => continue,
        };
        let on = on_state(lo, w).unwrap_or_default();
        let as_ = get_name(lo, w, b"AS").unwrap_or_default();
        let value = name_value(lo, v);
        let checked = matches!(kind, "checkbox" | "radio") && !on.is_empty() && (as_ == on || (as_.is_empty() && value == on));
        let flags = get_num(lo, w, b"F").unwrap_or(0.0) as i64;
        if flags & 2 != 0 {
            continue; // hidden
        }
        out.push(FieldInfo {
            id: id_str(wid),
            name: full_name(lo, &ch),
            kind: kind.into(),
            value: if ff & FF_PASSWORD != 0 { String::new() } else { value },
            on_value: on,
            checked,
            options: options(lo, inherited(lo, &ch, b"Opt")),
            rect: gv.rect_to_display(rect),
            multiline: ff & FF_MULTILINE != 0,
            readonly: ff & FF_READONLY != 0,
            max_len: inherited(lo, &ch, b"MaxLen").and_then(|o| o.as_i64().ok()).unwrap_or(0).max(0) as u32,
            font_size: da_size(lo, &ch),
        });
    }
    out
}

/// Widgets of the field `fid` (its kids, or the field itself when it is a widget).
fn widgets_of(lo: &Document, fid: ObjectId) -> Vec<ObjectId> {
    let Ok(d) = get_dict(lo, fid) else { return Vec::new() };
    let mut out = Vec::new();
    if let Ok(Object::Array(kids)) = d.get(b"Kids").map(|o| deref(lo, o)) {
        for k in kids.iter().filter_map(|o| o.as_reference().ok()) {
            let is_widget = get_dict(lo, k).map(|kd| get_name(lo, kd, b"Subtype").as_deref() == Some("Widget") || !kd.has(b"T")).unwrap_or(false);
            if is_widget {
                out.push(k);
            } else {
                out.extend(widgets_of(lo, k));
            }
        }
    }
    if out.is_empty() {
        out.push(fid);
    }
    out
}

/// Appearance of a text-like widget (text, combo, list) showing `text`.
fn text_appearance(lo: &mut Document, wid: ObjectId, text: &str, multiline: bool, size: f32, gn_rot: i32) -> Result<()> {
    let (rect, bg, border) = {
        let w = get_dict(lo, wid)?;
        let rect = get_rect(lo, w, b"Rect").ok_or_else(|| anyhow!("필드 위치를 읽을 수 없음"))?;
        let mk = dict_get(lo, w, b"MK").and_then(|o| o.as_dict().ok());
        let bg = mk.and_then(|m| get_floats(lo, m, b"BG")).filter(|v| v.len() == 3);
        let border = mk.and_then(|m| get_floats(lo, m, b"BC")).filter(|v| v.len() == 3);
        (rect, bg, border)
    };
    let (bw, bh) = ((rect[2] - rect[0]).abs(), (rect[3] - rect[1]).abs());
    let mut c = Content::new();
    let mut res = Res::default();
    let mut fs = FontSet::new();
    if let Some(b) = &bg {
        c.fill_color([b[0], b[1], b[2]]).rect(0.0, 0.0, bw, bh).op("f");
    }
    if let Some(b) = &border {
        c.stroke_color([b[0], b[1], b[2]]).line_width(1.0).rect(0.5, 0.5, bw - 1.0, bh - 1.0).stroke();
    }
    c.op("/Tx BMC").q().rect(1.0, 1.0, bw - 2.0, bh - 2.0).op("W n");
    if !text.is_empty() {
        let mut st = TextStyle::default();
        let pad = 2.0;
        st.size = if size > 0.0 { size } else if multiline { 10.0 } else { ((bh - 2.0 * pad) * 0.72).clamp(4.0, 12.0) };
        let f = fs.style_font(&st)?;
        if multiline {
            let (lines, _, _) = measure_block(&mut fs, f, text, &st, Some((bw - 2.0 * pad).max(st.size)));
            fs.draw_lines(&mut c, f, &lines, &st, pad, bh - pad, bw - 2.0 * pad);
        } else {
            let one = text.replace(['\r', '\n'], " ");
            if size <= 0.0 {
                // auto size: shrink to fit the width
                let em = fs.measure(f, &one).max(1.0);
                st.size = st.size.min((bw - 2.0 * pad) / em * 1000.0).max(3.0);
            }
            let (lines, _, h) = measure_block(&mut fs, f, &one, &st, None);
            let top = (bh + h) / 2.0;
            fs.draw_lines(&mut c, f, &lines, &st, pad, top, f32::MAX / 4.0);
        }
    }
    c.qq().op("EMC");
    let _ = gn_rot;
    let fonts = fs.write_all(lo)?;
    res.fonts.extend(fonts);
    let form = add_form(lo, [0.0, 0.0, bw, bh], &c, &res, None, None);
    let w = get_dict_mut(lo, wid)?;
    let mut ap = Dictionary::new();
    ap.set("N", form);
    w.set("AP", ap);
    Ok(())
}

#[derive(Deserialize, Debug, Clone)]
pub struct FieldValue {
    /// text / choice value
    #[serde(default)]
    pub text: String,
    /// check boxes and radio buttons
    #[serde(default)]
    pub checked: bool,
}

/// Fill in a field through one of its widgets.
pub fn set_value(lo: &mut Document, widget_id: &str, v: &FieldValue, gn: &PageGeom) -> Result<()> {
    let wid = parse_id(widget_id)?;
    let ch = chain(lo, wid);
    let ft = inherited(lo, &ch, b"FT").and_then(|o| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
    let ff = inherited(lo, &ch, b"Ff").and_then(|o| o.as_i64().ok()).unwrap_or(0);
    if ff & FF_READONLY != 0 {
        bail!("읽기 전용 필드");
    }
    let fid = field_id(lo, &ch);
    let size = da_size(lo, &ch);
    match ft.as_str() {
        "Tx" | "Ch" => {
            let max = inherited(lo, &ch, b"MaxLen").and_then(|o| o.as_i64().ok()).unwrap_or(0);
            let mut text = v.text.clone();
            if max > 0 && ft == "Tx" {
                text = text.chars().take(max as usize).collect();
            }
            get_dict_mut(lo, fid)?.set("V", text_obj(&text));
            let shown = if ff & FF_PASSWORD != 0 { "•".repeat(text.chars().count()) } else { text.clone() };
            for w in widgets_of(lo, fid) {
                text_appearance(lo, w, &shown, ft == "Tx" && ff & FF_MULTILINE != 0, size, gn.rot)?;
            }
        }
        "Btn" if ff & FF_PUSHBUTTON == 0 => {
            let on = {
                let w = get_dict(lo, wid)?;
                on_state(lo, w).unwrap_or_else(|| "Yes".into())
            };
            let radio = ff & FF_RADIO != 0;
            let new_v = if v.checked { on.clone() } else { "Off".to_string() };
            if radio && !v.checked {
                return Ok(()); // a radio button is turned off by choosing another one
            }
            get_dict_mut(lo, fid)?.set("V", name(&new_v));
            for w in widgets_of(lo, fid) {
                let ws = {
                    let d = get_dict(lo, w)?;
                    on_state(lo, d)
                };
                let st = match ws {
                    Some(s) if s == new_v => s,
                    _ => "Off".into(),
                };
                get_dict_mut(lo, w)?.set("AS", name(&st));
            }
        }
        _ => bail!("이 필드는 값을 넣을 수 없음"),
    }
    Ok(())
}

fn acroform(lo: &mut Document) -> Result<ObjectId> {
    let root = lo.trailer.get(b"Root").and_then(|o| o.as_reference()).map_err(|_| anyhow!("문서 카탈로그를 찾을 수 없음"))?;
    let existing = get_dict(lo, root)?.get(b"AcroForm").ok().cloned();
    let id = match existing {
        Some(Object::Reference(r)) => r,
        Some(Object::Dictionary(d)) => {
            let r = lo.add_object(Object::Dictionary(d));
            get_dict_mut(lo, root)?.set("AcroForm", r);
            r
        }
        _ => {
            let mut helv = Dictionary::new();
            helv.set("Type", name("Font"));
            helv.set("Subtype", name("Type1"));
            helv.set("BaseFont", name("Helvetica"));
            helv.set("Encoding", name("WinAnsiEncoding"));
            let helv = lo.add_object(helv);
            let mut fonts = Dictionary::new();
            fonts.set("Helv", helv);
            let mut dr = Dictionary::new();
            dr.set("Font", fonts);
            let mut af = Dictionary::new();
            af.set("Fields", Object::Array(Vec::new()));
            af.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
            af.set("DR", dr);
            let r = lo.add_object(af);
            get_dict_mut(lo, root)?.set("AcroForm", r);
            r
        }
    };
    Ok(id)
}

fn all_names(lo: &Document, af: ObjectId) -> Vec<String> {
    let mut out = Vec::new();
    let fields = get_dict(lo, af).ok().and_then(|d| d.get(b"Fields").ok()).map(|o| deref(lo, o).clone());
    fn walk(lo: &Document, arr: &[Object], prefix: &str, out: &mut Vec<String>) {
        for o in arr {
            let Ok(id) = o.as_reference() else { continue };
            let Ok(d) = get_dict(lo, id) else { continue };
            let t = d.get(b"T").ok().and_then(|o| obj_text(lo, o)).unwrap_or_default();
            let full = if prefix.is_empty() { t.clone() } else if t.is_empty() { prefix.to_string() } else { format!("{prefix}.{t}") };
            if !full.is_empty() {
                out.push(full.clone());
            }
            if let Ok(Object::Array(kids)) = d.get(b"Kids").map(|o| deref(lo, o)) {
                walk(lo, kids, &full, out);
            }
        }
    }
    if let Some(Object::Array(a)) = fields {
        walk(lo, &a, "", &mut out);
    }
    out
}

#[derive(Deserialize, Debug, Clone)]
pub struct NewField {
    /// text | checkbox
    pub kind: String,
    /// display rect
    pub rect: [f32; 4],
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub multiline: bool,
    /// 0 = auto
    #[serde(default)]
    pub font_size: f32,
}

/// Create a text field or a check box; returns the widget id.
pub fn add_field(lo: &mut Document, page: &PageInfo, gv: &PageGeom, nf: &NewField) -> Result<String> {
    let af = acroform(lo)?;
    let names = all_names(lo, af);
    let base = if nf.name.trim().is_empty() { if nf.kind == "checkbox" { "체크박스" } else { "텍스트필드" }.to_string() } else { nf.name.trim().to_string() };
    let mut fname = base.clone();
    let mut n = 1;
    while names.contains(&fname) {
        n += 1;
        fname = format!("{base}{n}");
    }
    let r = gv.rect_to_user(nf.rect);
    let rect = [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])];
    let (bw, bh) = (rect[2] - rect[0], rect[3] - rect[1]);
    let mut d = Dictionary::new();
    d.set("Type", name("Annot"));
    d.set("Subtype", name("Widget"));
    d.set("T", text_obj(&fname));
    d.set("Rect", rect_obj(rect));
    d.set("F", 4);
    d.set("P", page.id);
    d.set("NM", text_obj(&new_id()));
    let mut mk = Dictionary::new();
    mk.set("BC", floats_obj(&[0.55, 0.55, 0.6]));
    mk.set("BG", floats_obj(&[1.0, 1.0, 1.0]));
    if nf.kind == "checkbox" {
        mk.set("CA", Object::string_literal("4"));
        d.set("FT", name("Btn"));
        d.set("DA", Object::string_literal("/ZaDb 0 Tf 0 g"));
        d.set("V", name("Off"));
        d.set("AS", name("Off"));
        d.set("MK", mk);
        // on / off appearances: a box, and a check mark drawn as a path
        let boxc = |c: &mut Content| {
            c.fill_color([1.0, 1.0, 1.0]).rect(0.0, 0.0, bw, bh).op("f");
            c.stroke_color([0.55, 0.55, 0.6]).line_width(1.0).rect(0.5, 0.5, bw - 1.0, bh - 1.0).stroke();
        };
        let mut off = Content::new();
        boxc(&mut off);
        let mut on = Content::new();
        boxc(&mut on);
        let s = bw.min(bh);
        let (ox, oy) = ((bw - s) / 2.0, (bh - s) / 2.0);
        on.stroke_color([0.1, 0.1, 0.12]).line_width((s * 0.12).max(1.0)).round_caps();
        on.op("1 j").m(ox + s * 0.22, oy + s * 0.52).l(ox + s * 0.42, oy + s * 0.3).l(ox + s * 0.78, oy + s * 0.74).stroke();
        let res = Res::default();
        let on_id = add_form(lo, [0.0, 0.0, bw, bh], &on, &res, None, None);
        let off_id = add_form(lo, [0.0, 0.0, bw, bh], &off, &res, None, None);
        let mut nd = Dictionary::new();
        nd.set("Yes", on_id);
        nd.set("Off", off_id);
        let mut ap = Dictionary::new();
        ap.set("N", nd);
        d.set("AP", ap);
    } else {
        d.set("FT", name("Tx"));
        let size = if nf.font_size > 0.0 { nf.font_size } else { 0.0 };
        d.set("DA", Object::string_literal(format!("/Helv {} Tf 0 g", fmt(size))));
        d.set("V", text_obj(""));
        if nf.multiline {
            d.set("Ff", FF_MULTILINE);
        }
        d.set("MK", mk);
    }
    let wid = lo.add_object(d);
    if nf.kind != "checkbox" {
        text_appearance(lo, wid, "", nf.multiline, nf.font_size, 0)?;
    }
    // page /Annots and AcroForm /Fields
    {
        let pd = get_dict_mut(lo, page.id)?;
        match pd.get_mut(b"Annots") {
            Ok(Object::Array(a)) => a.push(Object::Reference(wid)),
            Ok(Object::Reference(r)) => {
                let r = *r;
                if let Ok(Object::Array(a)) = lo.get_object_mut(r) {
                    a.push(Object::Reference(wid));
                }
            }
            _ => pd.set("Annots", Object::Array(vec![Object::Reference(wid)])),
        }
    }
    let afd = get_dict_mut(lo, af)?;
    match afd.get_mut(b"Fields") {
        Ok(Object::Array(a)) => a.push(Object::Reference(wid)),
        Ok(Object::Reference(r)) => {
            let r = *r;
            if let Ok(Object::Array(a)) = lo.get_object_mut(r) {
                a.push(Object::Reference(wid));
            }
        }
        _ => afd.set("Fields", Object::Array(vec![Object::Reference(wid)])),
    }
    Ok(id_str(wid))
}

/// Move / resize a widget (display rect) and redraw text appearances.
pub fn move_field(lo: &mut Document, widget_id: &str, rect: [f32; 4], gv: &PageGeom) -> Result<()> {
    let wid = parse_id(widget_id)?;
    let r = gv.rect_to_user(rect);
    let ur = [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])];
    get_dict_mut(lo, wid)?.set("Rect", rect_obj(ur));
    let ch = chain(lo, wid);
    let ft = inherited(lo, &ch, b"FT").and_then(|o| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
    if ft == "Tx" || ft == "Ch" {
        let fid = field_id(lo, &ch);
        let ff = inherited(lo, &ch, b"Ff").and_then(|o| o.as_i64().ok()).unwrap_or(0);
        let text = get_dict(lo, fid).ok().and_then(|d| d.get(b"V").ok()).and_then(|o| obj_text(lo, deref(lo, o))).unwrap_or_default();
        let size = da_size(lo, &ch);
        text_appearance(lo, wid, &text, ft == "Tx" && ff & FF_MULTILINE != 0, size, gv.rot)?;
    }
    Ok(())
}

/// Delete a widget (and its field when it was the field's only widget).
pub fn delete_field(lo: &mut Document, page_id: ObjectId, widget_id: &str) -> Result<()> {
    let wid = parse_id(widget_id)?;
    let remove_ref = |a: &mut Vec<Object>, id: ObjectId| a.retain(|o| o.as_reference().ok() != Some(id));
    // from the page
    {
        let pd = get_dict_mut(lo, page_id)?;
        match pd.get_mut(b"Annots") {
            Ok(Object::Array(a)) => remove_ref(a, wid),
            Ok(Object::Reference(r)) => {
                let r = *r;
                if let Ok(Object::Array(a)) = lo.get_object_mut(r) {
                    remove_ref(a, wid);
                }
            }
            _ => {}
        }
    }
    // from the field tree
    let parent = get_dict(lo, wid)?.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    match parent {
        Some(p) => {
            if let Ok(pd) = get_dict_mut(lo, p) {
                if let Ok(Object::Array(k)) = pd.get_mut(b"Kids") {
                    remove_ref(k, wid);
                }
            }
        }
        None => {
            if let Ok(af) = acroform(lo) {
                if let Ok(afd) = get_dict_mut(lo, af) {
                    match afd.get_mut(b"Fields") {
                        Ok(Object::Array(a)) => remove_ref(a, wid),
                        Ok(Object::Reference(r)) => {
                            let r = *r;
                            if let Ok(Object::Array(a)) = lo.get_object_mut(r) {
                                remove_ref(a, wid);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    lo.objects.remove(&wid);
    Ok(())
}
