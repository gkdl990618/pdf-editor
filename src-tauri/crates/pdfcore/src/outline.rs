//! Bookmarks (outlines) and links.

use crate::doc::{Doc, PageInfo};
use crate::geom::PageGeom;
use crate::util::*;
use anyhow::Result;
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<usize>,
    /// display-space y of the destination (top), if known
    pub top: Option<f32>,
    #[serde(default)]
    pub children: Vec<OutlineItem>,
    #[serde(default)]
    pub open: bool,
}

pub fn read_outline(doc: &Doc) -> Vec<OutlineItem> {
    let pdf = doc.pdf();
    let Some(root) = pdf.bookmarks().root() else { return vec![] };
    let mut out = Vec::new();
    let mut cur = Some(root);
    let mut guard = 0;
    while let Some(b) = cur {
        guard += 1;
        if guard > 5000 {
            break;
        }
        out.push(read_item(doc, &b, 0));
        cur = b.next_sibling();
    }
    out
}

fn read_item(doc: &Doc, b: &PdfBookmark, depth: u32) -> OutlineItem {
    let (mut page, mut top) = (None, None);
    if let Some(d) = b.destination() {
        (page, top) = dest_page_top(doc, &d);
    }
    if page.is_none() {
        if let Some(a) = b.action() {
            if let Some(l) = a.as_local_destination_action() {
                if let Ok(d) = l.destination() {
                    (page, top) = dest_page_top(doc, &d);
                }
            }
        }
    }
    let mut children = Vec::new();
    if depth < 30 {
        let mut c = b.first_child();
        let mut guard = 0;
        while let Some(ch) = c {
            guard += 1;
            if guard > 5000 {
                break;
            }
            children.push(read_item(doc, &ch, depth + 1));
            c = ch.next_sibling();
        }
    }
    OutlineItem { title: b.title().unwrap_or_default(), page, top, children, open: false }
}

fn dest_page_top(doc: &Doc, d: &PdfDestination) -> (Option<usize>, Option<f32>) {
    let Ok(pi) = d.page_index() else { return (None, None) };
    let pi = pi as usize;
    if pi >= doc.page_count() {
        return (None, None);
    }
    let mut top = None;
    if let Ok(PdfDestinationViewSettings::SpecificCoordinatesAndZoom(_x, Some(y), _z)) = d.view_settings() {
        let g = doc.geom(pi);
        top = Some(g.to_display(g.crop[0], y.value).1.max(0.0));
    }
    (Some(pi), top)
}

/// Replace the document outline with `items`.
pub fn write_outline(lo: &mut Document, pages: &[PageInfo], items: &[OutlineItem]) -> Result<()> {
    if items.is_empty() {
        lo.catalog_mut()?.remove(b"Outlines");
        return Ok(());
    }
    let root_id = lo.new_object_id();
    let (first, last, count) = write_level(lo, pages, items, root_id)?;
    let mut root = Dictionary::new();
    root.set("Type", name("Outlines"));
    root.set("First", first);
    root.set("Last", last);
    root.set("Count", count as i64);
    lo.objects.insert(root_id, Object::Dictionary(root));
    let cat = lo.catalog_mut()?;
    cat.set("Outlines", root_id);
    Ok(())
}

fn write_level(lo: &mut Document, pages: &[PageInfo], items: &[OutlineItem], parent: ObjectId) -> Result<(ObjectId, ObjectId, usize)> {
    let ids: Vec<ObjectId> = items.iter().map(|_| lo.new_object_id()).collect();
    let mut total = items.len();
    for (i, it) in items.iter().enumerate() {
        let mut d = Dictionary::new();
        d.set("Title", text_obj(&it.title));
        d.set("Parent", parent);
        if i > 0 {
            d.set("Prev", ids[i - 1]);
        }
        if i + 1 < ids.len() {
            d.set("Next", ids[i + 1]);
        }
        if let Some(p) = it.page.filter(|&p| p < pages.len()) {
            let pi = &pages[p];
            let g = PageGeom { crop: pi.crop, rot: pi.rot };
            let top_user = it.top.map(|t| g.to_user(0.0, t).1).unwrap_or(pi.crop[3]);
            d.set("Dest", Object::Array(vec![Object::Reference(pi.id), name("XYZ"), Object::Null, Object::Real(round3(top_user)), Object::Null]));
        }
        if !it.children.is_empty() {
            let (f, l, c) = write_level(lo, pages, &it.children, ids[i])?;
            d.set("First", f);
            d.set("Last", l);
            d.set("Count", if it.open { c as i64 } else { -(c as i64) });
            if it.open {
                total += c;
            }
        }
        lo.objects.insert(ids[i], Object::Dictionary(d));
    }
    Ok((ids[0], ids[ids.len() - 1], total))
}

/// Create bookmarks from headings (text noticeably larger than body text).
pub fn auto_outline(doc: &mut Doc) -> Result<Vec<OutlineItem>> {
    struct Cand {
        page: usize,
        top: f32,
        size: f32,
        text: String,
    }
    let n = doc.page_count();
    let mut cands: Vec<Cand> = Vec::new();
    let mut size_hist: std::collections::HashMap<i32, usize> = std::collections::HashMap::new();
    for p in 0..n {
        let t = crate::text::page_text(doc, p)?;
        // split into lines
        let mut line = String::new();
        let mut lsize = 0.0f32;
        let mut ltop = f32::MAX;
        let mut lcount = 0usize;
        let flush = |line: &mut String, lsize: &mut f32, ltop: &mut f32, lcount: &mut usize, cands: &mut Vec<Cand>, hist: &mut std::collections::HashMap<i32, usize>| {
            let txt = line.trim().to_string();
            if !txt.is_empty() && *lcount > 0 {
                let avg = *lsize / *lcount as f32;
                *hist.entry((avg * 2.0).round() as i32).or_insert(0) += txt.chars().count();
                cands.push(Cand { page: p, top: *ltop, size: avg, text: txt });
            }
            line.clear();
            *lsize = 0.0;
            *ltop = f32::MAX;
            *lcount = 0;
        };
        for i in 0..t.len() {
            let c = &t.chars[i];
            if c == "\r" || c == "\n" || c == "\r\n" {
                flush(&mut line, &mut lsize, &mut ltop, &mut lcount, &mut cands, &mut size_hist);
                continue;
            }
            if !t.is_empty_box(i) && t.sizes[i] > 0.0 {
                lsize += t.sizes[i];
                lcount += 1;
                ltop = ltop.min(t.rect(i)[1]);
            }
            line.push_str(c);
        }
        flush(&mut line, &mut lsize, &mut ltop, &mut lcount, &mut cands, &mut size_hist);
    }
    // body size = most common size weighted by characters
    let body = size_hist.iter().max_by_key(|(_, c)| **c).map(|(s, _)| *s as f32 / 2.0).unwrap_or(10.0);
    let mut heads: Vec<&Cand> = cands
        .iter()
        .filter(|c| c.size >= body * 1.2 && c.text.chars().count() <= 100 && c.text.chars().any(|ch| ch.is_alphabetic()))
        .collect();
    // ignore lines that repeat on many pages (running headers)
    let mut freq: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for h in &heads {
        *freq.entry(h.text.as_str()).or_insert(0) += 1;
    }
    let limit = (n / 3).max(3);
    heads.retain(|h| freq[h.text.as_str()] < limit);
    // distinct heading sizes -> levels (max 3)
    let mut sizes: Vec<i32> = heads.iter().map(|h| (h.size * 2.0).round() as i32).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    sizes.truncate(3);
    let level_of = |s: f32| -> Option<usize> {
        let k = (s * 2.0).round() as i32;
        sizes.iter().position(|&x| x == k).or_else(|| if k > *sizes.last().unwrap_or(&0) { Some(sizes.len().saturating_sub(1)) } else { None })
    };
    let mut root: Vec<OutlineItem> = Vec::new();
    for h in heads {
        let Some(level) = level_of(h.size) else { continue };
        let item = OutlineItem { title: h.text.clone(), page: Some(h.page), top: Some((h.top - 4.0).max(0.0)), children: vec![], open: false };
        let mut list = &mut root;
        for _ in 0..level {
            if list.is_empty() {
                break;
            }
            let last = list.len() - 1;
            list = &mut list[last].children;
        }
        list.push(item);
    }
    Ok(root)
}

#[derive(Serialize, Clone)]
pub struct LinkInfo {
    pub rect: [f32; 4],
    pub page: Option<usize>,
    pub top: Option<f32>,
    pub uri: Option<String>,
}

pub fn page_links(doc: &Doc, page: usize) -> Result<Vec<LinkInfo>> {
    doc.check_page(page)?;
    let g = doc.geom(page);
    let p = doc.pdf().pages().get(page as i32).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let mut out = Vec::new();
    let links = p.links();
    for i in 0..links.len() {
        let Ok(l) = links.get(i) else { continue };
        let Ok(r) = l.rect() else { continue };
        let rect = g.rect_to_display([r.left().value, r.bottom().value, r.right().value, r.top().value]);
        let mut info = LinkInfo { rect, page: None, top: None, uri: None };
        if let Some(d) = l.destination() {
            if let Ok(pi) = d.page_index() {
                info.page = Some(pi as usize);
                if let Ok(PdfDestinationViewSettings::SpecificCoordinatesAndZoom(_x, Some(y), _z)) = d.view_settings() {
                    if (pi as usize) < doc.page_count() {
                        let g2 = doc.geom(pi as usize);
                        info.top = Some(g2.to_display(g2.crop[0], y.value).1.max(0.0));
                    }
                }
            }
        }
        if let Some(a) = l.action() {
            if let Some(u) = a.as_uri_action() {
                info.uri = u.uri().ok();
            } else if let Some(ld) = a.as_local_destination_action() {
                if let Ok(d) = ld.destination() {
                    if let Ok(pi) = d.page_index() {
                        info.page = Some(pi as usize);
                    }
                }
            }
        }
        if info.page.is_some() || info.uri.is_some() {
            out.push(info);
        }
    }
    Ok(out)
}
