//! Copy & paste of annotations that the editor did not create itself (raw dictionary copy).
//! Our own annotations and objects are pasted by re-creating them from their models.

use crate::util::*;
use anyhow::{anyhow, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::HashMap;

/// A copied annotation: its dictionary and everything it references, in a small document.
pub struct RawAnnot {
    pub doc: Document,
    pub dict: Dictionary,
}

const SKIP: &[&[u8]] = &[b"P", b"Parent", b"Popup", b"IRT", b"StructParent"];

pub(crate) fn copy_obj(o: &Object, from: &Document, to: &mut Document, map: &mut HashMap<ObjectId, ObjectId>, pages: &[ObjectId]) -> Object {
    match o {
        Object::Reference(id) => {
            if pages.contains(id) {
                return Object::Null;
            }
            if let Some(n) = map.get(id) {
                return Object::Reference(*n);
            }
            let Ok(src) = from.get_object(*id) else { return Object::Null };
            let n = to.new_object_id();
            map.insert(*id, n);
            let src = src.clone();
            let copied = copy_obj(&src, from, to, map, pages);
            to.objects.insert(n, copied);
            Object::Reference(n)
        }
        Object::Array(a) => Object::Array(a.iter().map(|x| copy_obj(x, from, to, map, pages)).collect()),
        Object::Dictionary(d) => Object::Dictionary(copy_dict(d, from, to, map, pages)),
        Object::Stream(s) => {
            let mut s2 = s.clone();
            s2.dict = copy_dict(&s.dict, from, to, map, pages);
            Object::Stream(s2)
        }
        other => other.clone(),
    }
}

fn copy_dict(d: &Dictionary, from: &Document, to: &mut Document, map: &mut HashMap<ObjectId, ObjectId>, pages: &[ObjectId]) -> Dictionary {
    let mut out = Dictionary::new();
    for (k, v) in d.iter() {
        if SKIP.contains(&k.as_slice()) {
            continue;
        }
        out.set(k.clone(), copy_obj(v, from, to, map, pages));
    }
    out
}

/// Copy the annotation `annot` (with its appearance, fonts, images …) out of `lo`.
pub fn copy_annot(lo: &Document, annot: ObjectId) -> Result<RawAnnot> {
    let d = get_dict(lo, annot).map_err(|_| anyhow!("주석을 찾을 수 없음"))?.clone();
    let pages: Vec<ObjectId> = lo.get_pages().values().copied().collect();
    let mut doc = Document::with_version("1.7");
    let mut map = HashMap::new();
    let dict = copy_dict(&d, lo, &mut doc, &mut map, &pages);
    Ok(RawAnnot { doc, dict })
}

fn shift_nums(o: &mut Object, dx: f32, dy: f32) {
    if let Object::Array(a) = o {
        for (i, v) in a.iter_mut().enumerate() {
            if let Ok(f) = v.as_float() {
                *v = Object::Real(f + if i % 2 == 0 { dx } else { dy });
            }
        }
    }
}

/// Paste a copied annotation onto page `page_id`, moved by (dx, dy) in PDF user space.
pub fn paste_annot(lo: &mut Document, page_id: ObjectId, raw: &RawAnnot, dx: f32, dy: f32) -> Result<ObjectId> {
    let mut map = HashMap::new();
    let mut dict = copy_dict(&raw.dict, &raw.doc, lo, &mut map, &[]);
    for key in [b"Rect".as_slice(), b"QuadPoints", b"Vertices", b"L", b"CL"] {
        if let Ok(v) = dict.get_mut(key) {
            shift_nums(v, dx, dy);
        }
    }
    if let Ok(Object::Array(ink)) = dict.get_mut(b"InkList") {
        for path in ink.iter_mut() {
            shift_nums(path, dx, dy);
        }
    }
    dict.set("P", page_id);
    dict.set("NM", Object::string_literal(uuid::Uuid::new_v4().to_string()));
    let id = lo.add_object(dict);
    let page = get_dict_mut(lo, page_id)?;
    match page.get_mut(b"Annots") {
        Ok(Object::Array(a)) => a.push(Object::Reference(id)),
        _ => page.set("Annots", Object::Array(vec![Object::Reference(id)])),
    }
    Ok(id)
}
