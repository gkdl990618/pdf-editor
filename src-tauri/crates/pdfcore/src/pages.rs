//! Page-level operations on the (normalized) lopdf model.

use crate::content::{content_ids, set_contents};
use crate::doc::{normalize, page_ids, read_pages, set_page_ids, PageInfo};
use crate::geom::{mat_apply, norm_rect, PageGeom};
use crate::util::*;
use anyhow::{anyhow, bail, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub fn rotate_pages(lo: &mut Document, pages: &[PageInfo], idx: &[usize], delta: i32) -> Result<()> {
    for &i in idx {
        let p = pages.get(i).ok_or_else(|| anyhow!("잘못된 페이지"))?;
        let r = crate::geom::norm_rot((p.rot + delta) as i64);
        get_dict_mut(lo, p.id)?.set("Rotate", r as i64);
    }
    Ok(())
}

pub fn delete_pages(lo: &mut Document, idx: &[usize]) -> Result<()> {
    let ids = page_ids(lo)?;
    let del: HashSet<usize> = idx.iter().copied().collect();
    let keep: Vec<ObjectId> = ids.iter().enumerate().filter(|(i, _)| !del.contains(i)).map(|(_, id)| *id).collect();
    if keep.is_empty() {
        bail!("모든 페이지를 삭제할 수는 없음");
    }
    set_page_ids(lo, &keep)
}

/// Move the selected pages so that they start at position `to` (index in the final order).
pub fn move_pages(lo: &mut Document, idx: &[usize], to: usize) -> Result<()> {
    let ids = page_ids(lo)?;
    let sel: HashSet<usize> = idx.iter().copied().collect();
    let moving: Vec<ObjectId> = ids.iter().enumerate().filter(|(i, _)| sel.contains(i)).map(|(_, id)| *id).collect();
    let mut rest: Vec<ObjectId> = ids.iter().enumerate().filter(|(i, _)| !sel.contains(i)).map(|(_, id)| *id).collect();
    let at = to.min(rest.len());
    for (k, id) in moving.into_iter().enumerate() {
        rest.insert(at + k, id);
    }
    set_page_ids(lo, &rest)
}

/// Reorder all pages: `order[i]` = old index of the page at new position i.
pub fn reorder_pages(lo: &mut Document, order: &[usize]) -> Result<()> {
    let ids = page_ids(lo)?;
    let new: Vec<ObjectId> = order.iter().filter_map(|&i| ids.get(i).copied()).collect();
    if new.len() != ids.len() {
        bail!("잘못된 페이지 순서");
    }
    set_page_ids(lo, &new)
}

pub fn new_blank_page(lo: &mut Document, w: f32, h: f32) -> ObjectId {
    let content = lo.add_object(Stream::new(Dictionary::new(), Vec::new()));
    let mut page = Dictionary::new();
    page.set("Type", name("Page"));
    page.set("MediaBox", rect_obj([0.0, 0.0, w, h]));
    page.set("Resources", Dictionary::new());
    page.set("Contents", content);
    lo.add_object(page)
}

pub fn insert_blank(lo: &mut Document, at: usize, w: f32, h: f32, count: usize) -> Result<()> {
    let mut ids = page_ids(lo)?;
    let at = at.min(ids.len());
    for k in 0..count.max(1) {
        let id = new_blank_page(lo, w, h);
        ids.insert(at + k, id);
    }
    set_page_ids(lo, &ids)
}

/// Load an external PDF as a normalized lopdf document.
pub fn load_external(path: &Path, password: Option<&str>) -> Result<Document> {
    let bytes = std::fs::read(path).map_err(|e| anyhow!("파일을 읽을 수 없음 ({}): {e}", path.display()))?;
    let mut d = match password {
        Some(p) if !p.is_empty() => Document::load_mem_with_options(&bytes, lopdf::LoadOptions::with_password(p)),
        _ => Document::load_mem(&bytes),
    }
    .map_err(|e| anyhow!("PDF를 열 수 없음 ({}): {e}", path.display()))?;
    if d.is_encrypted() {
        d.decrypt(password.unwrap_or("")).map_err(|_| anyhow!("암호가 걸린 PDF입니다: {}", path.display()))?;
    }
    normalize(&mut d)?;
    Ok(d)
}

/// Deep-copy pages from `src` into `dst`. Returns the new page ids (not yet in the page tree).
pub fn import_pages(dst: &mut Document, src: &Document, src_pages: &[usize]) -> Result<Vec<ObjectId>> {
    let src_ids = page_ids(src)?;
    let all_pages: HashSet<ObjectId> = src_ids.iter().copied().collect();
    let mut map: HashMap<ObjectId, ObjectId> = HashMap::new();
    let mut queue: Vec<ObjectId> = Vec::new();
    let mut result = Vec::new();
    let mut wanted = HashSet::new();
    for &i in src_pages {
        let pid = *src_ids.get(i).ok_or_else(|| anyhow!("원본 페이지 번호가 범위를 벗어남: {}", i + 1))?;
        wanted.insert(pid);
    }
    // Each requested page gets its own copy (even when the same page is requested twice).
    let mut first_copy: HashMap<ObjectId, ObjectId> = HashMap::new();
    for &i in src_pages {
        let pid = src_ids[i];
        if let Some(&n) = first_copy.get(&pid) {
            // duplicate: shallow copy of the already imported page dict
            let d = get_dict(dst, n).cloned().unwrap_or_default();
            let nid = dst.add_object(d);
            result.push(nid);
            continue;
        }
        let n = dst.new_object_id();
        map.insert(pid, n);
        first_copy.insert(pid, n);
        queue.push(pid);
        result.push(n);
    }
    let mut done: HashSet<ObjectId> = HashSet::new();
    while let Some(old) = queue.pop() {
        if !done.insert(old) {
            continue;
        }
        let obj = match src.get_object(old) {
            Ok(o) => o.clone(),
            Err(_) => Object::Null,
        };
        let is_page = all_pages.contains(&old);
        let new_obj = remap(obj, &mut map, &mut queue, dst, src, &all_pages, &wanted, is_page);
        let nid = map[&old];
        dst.objects.insert(nid, new_obj);
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn remap(o: Object, map: &mut HashMap<ObjectId, ObjectId>, queue: &mut Vec<ObjectId>, dst: &mut Document, src: &Document, all_pages: &HashSet<ObjectId>, wanted: &HashSet<ObjectId>, is_page: bool) -> Object {
    match o {
        Object::Reference(id) => {
            if all_pages.contains(&id) && !wanted.contains(&id) {
                return Object::Null;
            }
            if let Some(n) = map.get(&id) {
                return Object::Reference(*n);
            }
            if !src.objects.contains_key(&id) {
                return Object::Null;
            }
            let n = dst.new_object_id();
            map.insert(id, n);
            queue.push(id);
            Object::Reference(n)
        }
        Object::Array(a) => Object::Array(a.into_iter().map(|v| remap(v, map, queue, dst, src, all_pages, wanted, false)).collect()),
        Object::Dictionary(d) => Object::Dictionary(remap_dict(d, map, queue, dst, src, all_pages, wanted, is_page)),
        Object::Stream(mut s) => {
            s.dict = remap_dict(s.dict, map, queue, dst, src, all_pages, wanted, false);
            Object::Stream(s)
        }
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
fn remap_dict(d: Dictionary, map: &mut HashMap<ObjectId, ObjectId>, queue: &mut Vec<ObjectId>, dst: &mut Document, src: &Document, all_pages: &HashSet<ObjectId>, wanted: &HashSet<ObjectId>, is_page: bool) -> Dictionary {
    let mut out = Dictionary::new();
    for (k, v) in d.into_iter() {
        if is_page && (k == b"Parent" || k == b"B" || k == b"StructParents" || k == b"PEWrapped") {
            continue;
        }
        out.set(k, remap(v, map, queue, dst, src, all_pages, wanted, false));
    }
    out
}

/// Insert pages of `src` at position `at` of `dst`.
pub fn insert_from(dst: &mut Document, src: &Document, src_pages: &[usize], at: usize) -> Result<Vec<ObjectId>> {
    let new = import_pages(dst, src, src_pages)?;
    let mut ids = page_ids(dst)?;
    let at = at.min(ids.len());
    for (k, id) in new.iter().enumerate() {
        ids.insert(at + k, *id);
    }
    set_page_ids(dst, &ids)?;
    // PEWrapped markers point to streams of the source document's wrapping; they were dropped.
    Ok(new)
}

/// Replace pages `dst_pages` (in order) with `src_pages` from `src`.
pub fn replace_pages(dst: &mut Document, dst_pages: &[usize], src: &Document, src_pages: &[usize]) -> Result<()> {
    if dst_pages.is_empty() || src_pages.is_empty() {
        bail!("바꿀 페이지를 선택하세요");
    }
    let new = import_pages(dst, src, src_pages)?;
    let ids = page_ids(dst)?;
    let first = *dst_pages.iter().min().unwrap();
    let remove: HashSet<usize> = dst_pages.iter().copied().collect();
    let mut out: Vec<ObjectId> = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if i == first {
            out.extend(new.iter().copied());
        }
        if !remove.contains(&i) {
            out.push(*id);
        }
    }
    set_page_ids(dst, &out)
}

/// New document containing only the given pages (keeps fonts, resources, annotations).
pub fn extract(lo: &Document, idx: &[usize]) -> Result<Document> {
    let mut d = Document::with_version(lo.version.clone());
    blank_like(&mut d);
    let new = import_pages(&mut d, lo, idx)?;
    set_page_ids(&mut d, &new)?;
    Ok(d)
}

fn blank_like(d: &mut Document) {
    let pages_id = d.new_object_id();
    let mut pages = Dictionary::new();
    pages.set("Type", name("Pages"));
    pages.set("Kids", Object::Array(vec![]));
    pages.set("Count", 0);
    d.objects.insert(pages_id, Object::Dictionary(pages));
    let mut cat = Dictionary::new();
    cat.set("Type", name("Catalog"));
    cat.set("Pages", pages_id);
    let cat_id = d.add_object(cat);
    d.trailer.set("Root", cat_id);
}

/// Merge several PDFs (path + 0-based page list). Adds one bookmark per file when `bookmarks`.
pub fn merge(items: &[(std::path::PathBuf, Vec<usize>)], bookmarks: bool) -> Result<Document> {
    if items.is_empty() {
        bail!("병합할 파일이 없음");
    }
    let mut d = Document::with_version("1.7");
    blank_like(&mut d);
    let mut all = Vec::new();
    let mut marks: Vec<(String, usize)> = Vec::new();
    for (path, pages) in items {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let src = if ext == "pdf" {
            load_external(path, None)?
        } else {
            images_to_document(&[path.clone()])?
        };
        let n = page_ids(&src)?.len();
        let sel: Vec<usize> = if pages.is_empty() { (0..n).collect() } else { pages.iter().copied().filter(|&p| p < n).collect() };
        if sel.is_empty() {
            continue;
        }
        marks.push((path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), all.len()));
        let new = import_pages(&mut d, &src, &sel)?;
        all.extend(new);
    }
    set_page_ids(&mut d, &all)?;
    if bookmarks {
        let items: Vec<crate::outline::OutlineItem> = marks
            .into_iter()
            .map(|(t, p)| crate::outline::OutlineItem { title: t, page: Some(p), top: None, children: vec![], open: false })
            .collect();
        let pages = read_pages(&d)?;
        crate::outline::write_outline(&mut d, &pages, &items)?;
    }
    Ok(d)
}

/// Build a document from image files: each image becomes an A4 page (orientation follows the image).
pub fn images_to_document(paths: &[std::path::PathBuf]) -> Result<Document> {
    let mut d = Document::with_version("1.7");
    blank_like(&mut d);
    let mut ids = Vec::new();
    for p in paths {
        let img = crate::images::embed_image_file(&mut d, p, false)?;
        let (iw, ih) = (img.width as f32, img.height as f32);
        let (pw, ph) = if iw > ih { (842.0, 595.0) } else { (595.0, 842.0) };
        let s = (pw / iw).min(ph / ih);
        let (w, h) = (iw * s, ih * s);
        let (x, y) = ((pw - w) / 2.0, (ph - h) / 2.0);
        let content = format!("q {} 0 0 {} {} {} cm /Im0 Do Q", fmt(w), fmt(h), fmt(x), fmt(y));
        let cid = d.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
        let mut xo = Dictionary::new();
        xo.set("Im0", img.id);
        let mut res = Dictionary::new();
        res.set("XObject", xo);
        let mut page = Dictionary::new();
        page.set("Type", name("Page"));
        page.set("MediaBox", rect_obj([0.0, 0.0, pw, ph]));
        page.set("Resources", res);
        page.set("Contents", cid);
        ids.push(d.add_object(page));
    }
    set_page_ids(&mut d, &ids)?;
    Ok(d)
}

/// Set the crop box of pages. `rect` is a display rect (view geometry) per page.
pub fn crop_pages(lo: &mut Document, pages: &[PageInfo], idx: &[usize], user_rects: &[[f32; 4]]) -> Result<()> {
    for (k, &i) in idx.iter().enumerate() {
        let p = pages.get(i).ok_or_else(|| anyhow!("잘못된 페이지"))?;
        let r = user_rects.get(k).or(user_rects.last()).copied().ok_or_else(|| anyhow!("자를 영역이 없음"))?;
        let r = norm_rect([r[0].max(p.media[0]), r[1].max(p.media[1]), r[2].min(p.media[2]), r[3].min(p.media[3])]);
        if r[2] - r[0] < 2.0 || r[3] - r[1] < 2.0 {
            bail!("자르기 영역이 너무 작음");
        }
        get_dict_mut(lo, p.id)?.set("CropBox", rect_obj(r));
    }
    Ok(())
}

/// Margins (display orientation, points) -> user rect for a page.
pub fn margins_to_user(g: &PageGeom, m: [f32; 4]) -> [f32; 4] {
    let (w, h) = g.display_size();
    g.rect_to_user([m[0], m[1], w - m[2], h - m[3]])
}

/// Change page size. `w`,`h` are the target display size (points).
/// mode: "fit" (scale content to fit, centered), "none" (keep scale, centered)
pub fn resize_pages(lo: &mut Document, pages: &[PageInfo], idx: &[usize], w: f32, h: f32, mode: &str) -> Result<()> {
    for &i in idx {
        let p = pages.get(i).ok_or_else(|| anyhow!("잘못된 페이지"))?.clone();
        let (tw, th) = if p.rot % 180 == 0 { (w, h) } else { (h, w) };
        let (cw, ch) = (p.crop[2] - p.crop[0], p.crop[3] - p.crop[1]);
        let s = if mode == "fit" { (tw / cw).min(th / ch) } else { 1.0 };
        let tx = (tw - cw * s) / 2.0 - p.crop[0] * s;
        let ty = (th - ch * s) / 2.0 - p.crop[1] * s;
        let m = [s, 0.0, 0.0, s, tx, ty];
        let pre = lo.add_object(Stream::new(Dictionary::new(), format!("q {} 0 0 {} {} {} cm\n", fmt(s), fmt(s), fmt(tx), fmt(ty)).into_bytes()));
        let post = lo.add_object(Stream::new(Dictionary::new(), b"\nQ\n".to_vec()));
        let mut items = content_ids(lo, p.id)?;
        items.insert(0, Object::Reference(pre));
        items.push(Object::Reference(post));
        set_contents(lo, p.id, items)?;
        {
            let d = get_dict_mut(lo, p.id)?;
            d.set("MediaBox", rect_obj([0.0, 0.0, tw, th]));
            d.remove(b"CropBox");
            d.remove(b"BleedBox");
            d.remove(b"TrimBox");
            d.remove(b"ArtBox");
            d.remove(b"PEWrapped");
        }
        transform_annotations(lo, p.id, &m)?;
    }
    Ok(())
}

/// Apply a transform to the geometry of all annotations on a page.
pub fn transform_annotations(lo: &mut Document, page_id: ObjectId, m: &[f32; 6]) -> Result<()> {
    let annots: Vec<ObjectId> = match get_dict(lo, page_id)?.get(b"Annots") {
        Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
        _ => vec![],
    };
    for id in annots {
        let Ok(d) = get_dict_mut(lo, id) else { continue };
        let tr_pts = |v: Vec<f32>| -> Vec<f32> {
            v.chunks(2)
                .flat_map(|c| {
                    if c.len() < 2 {
                        return vec![];
                    }
                    let (x, y) = mat_apply(m, c[0], c[1]);
                    vec![x, y]
                })
                .collect()
        };
        if let Ok(Object::Array(r)) = d.get(b"Rect") {
            let v: Vec<f32> = r.iter().map(|o| o.as_float().unwrap_or(0.0)).collect();
            if v.len() == 4 {
                let t = tr_pts(v);
                d.set("Rect", rect_obj(norm_rect([t[0], t[1], t[2], t[3]])));
            }
        }
        for key in [&b"QuadPoints"[..], b"L", b"Vertices", b"CL"] {
            if let Ok(Object::Array(r)) = d.get(key) {
                let v: Vec<f32> = r.iter().map(|o| o.as_float().unwrap_or(0.0)).collect();
                d.set(key.to_vec(), floats_obj(&tr_pts(v)));
            }
        }
        if let Ok(Object::Array(paths)) = d.get(b"InkList") {
            let np: Vec<Object> = paths
                .iter()
                .map(|p| {
                    let v: Vec<f32> = p.as_array().map(|a| a.iter().map(|o| o.as_float().unwrap_or(0.0)).collect()).unwrap_or_default();
                    floats_obj(&tr_pts(v))
                })
                .collect();
            d.set("InkList", Object::Array(np));
        }
    }
    Ok(())
}

pub fn set_box(lo: &mut Document, pages: &[PageInfo], idx: &[usize], which: &str, user_rects: &[[f32; 4]]) -> Result<()> {
    let key = match which {
        "media" => "MediaBox",
        "crop" => "CropBox",
        "bleed" => "BleedBox",
        "trim" => "TrimBox",
        "art" => "ArtBox",
        _ => bail!("알 수 없는 페이지 박스: {which}"),
    };
    for (k, &i) in idx.iter().enumerate() {
        let p = pages.get(i).ok_or_else(|| anyhow!("잘못된 페이지"))?;
        let r = norm_rect(user_rects.get(k).or(user_rects.last()).copied().ok_or_else(|| anyhow!("영역이 없음"))?);
        if r[2] - r[0] < 1.0 || r[3] - r[1] < 1.0 {
            bail!("페이지 박스가 너무 작음");
        }
        get_dict_mut(lo, p.id)?.set(key, rect_obj(r));
    }
    Ok(())
}

pub fn get_boxes(lo: &Document, page: &PageInfo) -> HashMap<String, [f32; 4]> {
    let mut m = HashMap::new();
    if let Ok(d) = get_dict(lo, page.id) {
        for (k, key) in [("media", b"MediaBox" as &[u8]), ("crop", b"CropBox"), ("bleed", b"BleedBox"), ("trim", b"TrimBox"), ("art", b"ArtBox")] {
            if let Some(r) = get_rect(lo, d, key) {
                m.insert(k.to_string(), r);
            }
        }
    }
    m.entry("crop".into()).or_insert(page.crop);
    m
}

/// Split each page into several pages, one per user-space region (e.g. two-page scans).
pub fn split_page_regions(lo: &mut Document, pages: &[PageInfo], idx: &[usize], regions_for: &dyn Fn(&PageInfo) -> Vec<[f32; 4]>) -> Result<()> {
    let ids = page_ids(lo)?;
    let sel: HashSet<usize> = idx.iter().copied().collect();
    let mut out = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if !sel.contains(&i) {
            out.push(*id);
            continue;
        }
        let regions = regions_for(&pages[i]);
        if regions.len() <= 1 {
            out.push(*id);
            continue;
        }
        let base = get_dict(lo, *id)?.clone();
        for (k, r) in regions.iter().enumerate() {
            let mut d = base.clone();
            d.set("CropBox", rect_obj(norm_rect(*r)));
            d.remove(b"Annots");
            let nid = if k == 0 {
                lo.objects.insert(*id, Object::Dictionary(d));
                *id
            } else {
                lo.add_object(d)
            };
            out.push(nid);
        }
    }
    set_page_ids(lo, &out)
}

/// Group page indices for splitting a document.
pub fn split_groups_every(count: usize, n: usize) -> Vec<Vec<usize>> {
    let n = n.max(1);
    (0..count).collect::<Vec<_>>().chunks(n).map(|c| c.to_vec()).collect()
}

pub fn save_document(d: &mut Document, path: &Path) -> Result<u64> {
    crate::doc::set_producer(d);
    d.prune_objects();
    d.compress();
    let mut bytes = Vec::new();
    d.save_to(&mut bytes).map_err(|e| anyhow!("저장 실패: {e}"))?;
    crate::doc::write_atomic(path, &bytes)?;
    Ok(bytes.len() as u64)
}

/// Estimate the serialized size of a page subset (used by split-by-size).
pub fn subset_size(lo: &Document, idx: &[usize]) -> Result<usize> {
    let mut d = extract(lo, idx)?;
    d.compress();
    let mut bytes = Vec::new();
    d.save_to(&mut bytes).map_err(|e| anyhow!("{e}"))?;
    Ok(bytes.len())
}

pub fn split_groups_by_size(lo: &Document, max_bytes: usize) -> Result<Vec<Vec<usize>>> {
    let n = page_ids(lo)?.len();
    let mut groups = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for i in 0..n {
        cur.push(i);
        if cur.len() > 1 && subset_size(lo, &cur)? > max_bytes {
            cur.pop();
            groups.push(std::mem::take(&mut cur));
            cur.push(i);
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    Ok(groups)
}
