//! Text comparison of two PDFs (word level).

use crate::annots::{self, AnnotModel};
use crate::doc::{Changed, Doc};
use anyhow::Result;
use serde::Serialize;
use similar::{capture_diff_slices_deadline, Algorithm, DiffOp};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct Word {
    text: String,
    page: usize,
    rect: [f32; 4],
}

#[derive(Serialize, Clone, Debug)]
pub struct DiffItem {
    /// insert | delete | replace
    pub kind: String,
    pub old_text: String,
    pub new_text: String,
    pub old_page: usize,
    pub new_page: usize,
    pub old_top: f32,
    pub new_top: f32,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct CompareStats {
    pub inserted: usize,
    pub deleted: usize,
    pub replaced: usize,
    pub old_words: usize,
    pub new_words: usize,
}

fn words(doc: &mut Doc) -> Result<Vec<Word>> {
    let mut out = Vec::new();
    for p in 0..doc.page_count() {
        let t = crate::text::page_text(doc, p)?;
        let mut cur = String::new();
        let mut r: Option<[f32; 4]> = None;
        let flush = |cur: &mut String, r: &mut Option<[f32; 4]>, out: &mut Vec<Word>| {
            if !cur.is_empty() {
                out.push(Word { text: std::mem::take(cur), page: p, rect: r.take().unwrap_or([0.0; 4]) });
            }
            *r = None;
        };
        for (i, ch) in t.chars.iter().enumerate() {
            if ch.trim().is_empty() {
                flush(&mut cur, &mut r, &mut out);
                continue;
            }
            let b = [t.boxes[i * 4], t.boxes[i * 4 + 1], t.boxes[i * 4 + 2], t.boxes[i * 4 + 3]];
            let valid = b[2] > b[0] && b[3] > b[1];
            if valid {
                r = Some(match r {
                    Some(a) => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
                    None => b,
                });
            }
            cur.push_str(ch);
        }
        flush(&mut cur, &mut r, &mut out);
    }
    Ok(out)
}

struct Mark {
    page: usize,
    rects: Vec<[f32; 4]>,
    color: &'static str,
    contents: String,
}

fn marks_for(ws: &[Word], color: &'static str, label: &str, text: &str, out: &mut Vec<Mark>) {
    let mut pages: Vec<usize> = ws.iter().map(|w| w.page).collect();
    pages.dedup();
    let short: String = text.chars().take(300).collect();
    for p in pages {
        let rects: Vec<[f32; 4]> = ws.iter().filter(|w| w.page == p && w.rect[2] > w.rect[0]).map(|w| w.rect).collect();
        if !rects.is_empty() {
            out.push(Mark { page: p, rects, color, contents: format!("{label}: {short}") });
        }
    }
}

/// Add all highlights in one undo step (one re-render).
fn apply_marks(doc: &mut Doc, marks: &[Mark]) -> Result<()> {
    if marks.is_empty() {
        return Ok(());
    }
    let geoms: Vec<(crate::geom::PageGeom, crate::geom::PageGeom)> = (0..doc.page_count()).map(|p| (doc.geom(p), doc.geom_noview(p))).collect();
    doc.edit("비교 표시", Changed::All, |lo, pages| {
        for m in marks {
            let am = AnnotModel { kind: "highlight".into(), rects: m.rects.clone(), rect: m.rects[0], color: m.color.into(), opacity: 0.45, contents: m.contents.clone(), author: "PDF 비교".into(), ..Default::default() };
            let (gv, gn) = &geoms[m.page];
            annots::create(lo, &pages[m.page], gv, gn, &am)?;
        }
        Ok(())
    })
}

/// Compare `old` with `new`, mark the differences in both (they should be copies) and list them.
pub fn compare(old: &mut Doc, new: &mut Doc, max_marks: usize) -> Result<(Vec<DiffItem>, CompareStats)> {
    let wa = words(old)?;
    let wb = words(new)?;
    let a: Vec<&str> = wa.iter().map(|w| w.text.as_str()).collect();
    let b: Vec<&str> = wb.iter().map(|w| w.text.as_str()).collect();
    let ops = capture_diff_slices_deadline(Algorithm::Myers, &a, &b, Some(Instant::now() + Duration::from_secs(30)));
    let mut items = Vec::new();
    let (mut old_marks, mut new_marks) = (Vec::new(), Vec::new());
    let mut stats = CompareStats { old_words: wa.len(), new_words: wb.len(), ..Default::default() };
    let join = |ws: &[Word]| ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let at = |ws: &[Word], i: usize| ws.get(i.min(ws.len().saturating_sub(1))).map(|w| (w.page, w.rect[1])).unwrap_or((0, 0.0));
    for op in ops {
        let (kind, o0, o1, n0, n1) = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Delete { old_index, old_len, new_index } => ("delete", old_index, old_index + old_len, new_index, new_index),
            DiffOp::Insert { old_index, new_index, new_len } => ("insert", old_index, old_index, new_index, new_index + new_len),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => ("replace", old_index, old_index + old_len, new_index, new_index + new_len),
        };
        let (ow, nw) = (&wa[o0..o1], &wb[n0..n1]);
        let (op_, ot) = if ow.is_empty() { at(&wa, o0) } else { (ow[0].page, ow[0].rect[1]) };
        let (np_, nt) = if nw.is_empty() { at(&wb, n0) } else { (nw[0].page, nw[0].rect[1]) };
        match kind {
            "insert" => stats.inserted += 1,
            "delete" => stats.deleted += 1,
            _ => stats.replaced += 1,
        }
        let (ot_s, nt_s) = (join(ow), join(nw));
        if items.len() < max_marks {
            if !ow.is_empty() {
                marks_for(ow, "#FF8A80", if kind == "delete" { "삭제됨" } else { "변경 전" }, &ot_s, &mut old_marks);
            }
            if !nw.is_empty() {
                marks_for(nw, "#8EDB92", if kind == "insert" { "추가됨" } else { "변경 후" }, &nt_s, &mut new_marks);
            }
        }
        items.push(DiffItem { kind: kind.into(), old_text: ot_s, new_text: nt_s, old_page: op_, new_page: np_, old_top: ot, new_top: nt });
    }
    apply_marks(old, &old_marks)?;
    apply_marks(new, &new_marks)?;
    Ok((items, stats))
}
