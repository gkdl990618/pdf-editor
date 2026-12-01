//! PDF → Word (.docx), Excel (.xlsx), PowerPoint (.pptx) and 한글 (.hwpx) with built-in writers.
//!
//! Text comes from PDFium's text page (so text inside forms and OCR layers is included) and is
//! grouped into segments → rows → lines. Figures (images and clusters of vector graphics) are
//! rendered as pictures, and the reading order follows one or two columns.

mod docx;
mod hwpx;
mod pptx;
mod xlsx;

use crate::doc::Doc;
use crate::render::Rgba;
use anyhow::{anyhow, bail, Result};
use pdfium_render::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize, Clone, Debug)]
pub struct ConvertOpts {
    /// 0-based page indices
    pub pages: Vec<usize>,
    /// include pictures (Word, 한글)
    #[serde(default = "yes")]
    pub images: bool,
    /// start every PDF page on a new page (Word, 한글)
    #[serde(default = "yes")]
    pub page_breaks: bool,
    /// drop running headers, footers and page numbers (Word, 한글)
    #[serde(default = "yes")]
    pub skip_headers: bool,
}

fn yes() -> bool {
    true
}

pub type Progress<'a> = &'a mut dyn FnMut(usize, usize);

pub fn to_docx(doc: &Doc, opts: &ConvertOpts, progress: Progress) -> Result<Vec<u8>> {
    let flow = build_flow(doc, opts, progress)?;
    docx::write(&flow)
}

pub fn to_hwpx(doc: &Doc, opts: &ConvertOpts, progress: Progress) -> Result<Vec<u8>> {
    let flow = build_flow(doc, opts, progress)?;
    let preview = opts.pages.first().and_then(|&p| crate::render::render_rgba(doc, p, 360.0 / doc.geom(p).display_size().0.max(1.0), true).ok());
    hwpx::write(&flow, preview.as_ref())
}

pub fn to_xlsx(doc: &Doc, opts: &ConvertOpts, progress: Progress) -> Result<Vec<u8>> {
    check_pages(doc, opts)?;
    let mut fonts = FontNames::default();
    let mut pages = Vec::new();
    for (i, &p) in opts.pages.iter().enumerate() {
        progress(i, opts.pages.len());
        let (pw, _h) = doc.geom(p).display_size();
        let segs = page_segments(doc, p, &mut fonts)?;
        let rows = rows_of(segs);
        let split = column_split(&rows, pw);
        pages.push((p, rows, split));
    }
    progress(opts.pages.len(), opts.pages.len());
    xlsx::write(&pages)
}

pub fn to_pptx(doc: &Doc, opts: &ConvertOpts, progress: Progress) -> Result<Vec<u8>> {
    check_pages(doc, opts)?;
    pptx::write(doc, opts, progress)
}

fn check_pages(doc: &Doc, opts: &ConvertOpts) -> Result<()> {
    if opts.pages.is_empty() {
        bail!("변환할 페이지가 없음");
    }
    for &p in &opts.pages {
        doc.check_page(p)?;
    }
    Ok(())
}

// ───────────────────────────── text model ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Style {
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: [u8; 3],
    /// installed family (primary / English name)
    pub font: String,
    /// localized (Korean) family name when the font has one, else `font`
    pub font_local: String,
}

impl Style {
    pub fn hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.color[0], self.color[1], self.color[2])
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Span {
    pub text: String,
    pub st: Style,
}

/// Text without large gaps, in one style run list (display coordinates: left, top, right, bottom).
#[derive(Clone, Debug)]
pub(crate) struct Seg {
    pub r: [f32; 4],
    pub spans: Vec<Span>,
    pub size: f32,
    pub invisible: bool,
}

impl Seg {
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect::<String>()
    }
    pub fn all_bold(&self) -> bool {
        self.spans.iter().filter(|s| !s.text.trim().is_empty()).all(|s| s.st.bold)
    }
    fn ends_space(&self) -> bool {
        self.spans.last().map(|x| x.text.ends_with(' ')).unwrap_or(true)
    }
    fn push(&mut self, c: char, st: &Style) {
        match self.spans.last_mut() {
            Some(last) if last.st == *st || c == ' ' => last.text.push(c),
            _ => self.spans.push(Span { text: c.to_string(), st: st.clone() }),
        }
    }
    fn trim_end(&mut self) {
        while let Some(last) = self.spans.last_mut() {
            let t = last.text.trim_end().len();
            last.text.truncate(t);
            if last.text.is_empty() {
                self.spans.pop();
            } else {
                break;
            }
        }
    }
}

/// Segments of one row that belong together (gaps below ~3 em).
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub r: [f32; 4],
    pub segs: Vec<Seg>,
}

impl Line {
    pub fn size(&self) -> f32 {
        // size of the longest text
        let mut best = (0usize, 0.0f32);
        for s in &self.segs {
            for sp in &s.spans {
                let n = sp.text.chars().filter(|c| !c.is_whitespace()).count();
                if n > best.0 || (n == best.0 && sp.st.size > best.1) {
                    best = (n, sp.st.size);
                }
            }
        }
        if best.1 > 0.0 {
            best.1
        } else {
            self.segs.iter().map(|s| s.size).fold(0.0, f32::max)
        }
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        for (i, g) in self.segs.iter().enumerate() {
            if i > 0 && !s.ends_with(' ') {
                s.push(' ');
            }
            s.push_str(&g.text());
        }
        s
    }
    pub fn all_bold(&self) -> bool {
        self.segs.iter().all(|s| s.all_bold())
    }
    pub fn invisible(&self) -> bool {
        self.segs.iter().all(|s| s.invisible)
    }
    /// spans with a space between segments (a tab for wide gaps when `tabs`)
    pub fn spans(&self, tabs: bool) -> Vec<Span> {
        let mut out: Vec<Span> = Vec::new();
        for (i, g) in self.segs.iter().enumerate() {
            for (k, sp) in g.spans.iter().enumerate() {
                let mut sp = sp.clone();
                if i > 0 && k == 0 {
                    let gap = g.r[0] - self.segs[i - 1].r[2];
                    sp.text.insert(0, if tabs && gap > 1.5 * g.size { '\t' } else { ' ' });
                }
                match out.last_mut() {
                    Some(last) if last.st == sp.st => last.text.push_str(&sp.text),
                    _ => out.push(sp),
                }
            }
        }
        out
    }
}

impl Line {
    /// tab positions (relative to `left`) of the wide gaps that `spans(true)` turns into tabs
    pub fn tab_stops(&self, left: f32) -> Vec<f32> {
        let mut v = Vec::new();
        for i in 1..self.segs.len() {
            let gap = self.segs[i].r[0] - self.segs[i - 1].r[2];
            if gap > 1.5 * self.segs[i].size {
                v.push((self.segs[i].r[0] - left).max(0.0));
            }
        }
        v
    }
}

/// A row part reads as running text (one cell) rather than table cells: a justified line
/// whose word gaps are stretched evenly, or a line without wide gaps.
pub(crate) fn is_text_run(segs: &[Seg], col: [f32; 2]) -> bool {
    if segs.len() <= 1 {
        return true;
    }
    let cw = (col[1] - col[0]).max(1.0);
    let size = segs.iter().map(|s| s.size).fold(0.0, f32::max).max(1.0);
    let gaps: Vec<f32> = segs.windows(2).map(|p| p[1].r[0] - p[0].r[2]).collect();
    let max_gap = gaps.iter().copied().fold(f32::MIN, f32::max);
    let min_gap = gaps.iter().copied().fold(f32::MAX, f32::min);
    let full = col[1] - segs[segs.len() - 1].r[2] < 0.06 * cw && segs[0].r[0] - col[0] < 0.2 * cw;
    if full && max_gap < 4.0 * size && max_gap < 2.0 * min_gap.max(0.3 * size) {
        return true;
    }
    max_gap < 1.5 * size
}

fn h(r: &[f32; 4]) -> f32 {
    (r[3] - r[1]).max(0.1)
}
fn w(r: &[f32; 4]) -> f32 {
    (r[2] - r[0]).max(0.0)
}
fn cy(r: &[f32; 4]) -> f32 {
    (r[1] + r[3]) / 2.0
}
fn union(a: &mut [f32; 4], b: &[f32; 4]) {
    a[0] = a[0].min(b[0]);
    a[1] = a[1].min(b[1]);
    a[2] = a[2].max(b[2]);
    a[3] = a[3].max(b[3]);
}
fn v_overlap(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    a[3].min(b[3]) - a[1].max(b[1])
}

/// Installed font names for PDF font names (memoized).
#[derive(Default)]
pub(crate) struct FontNames {
    cache: HashMap<String, (String, String)>,
    local: Option<HashMap<String, String>>,
}

impl FontNames {
    fn get(&mut self, pdf_name: &str) -> (String, String) {
        if let Some(v) = self.cache.get(pdf_name) {
            return v.clone();
        }
        let low = pdf_name.to_lowercase();
        let alias = if low.contains("helvetica") || low.contains("arial") {
            Some("Arial")
        } else if low.contains("myeong") || low.contains("batang") || low.contains("mincho") || low.contains("songti") || low.contains("simsun") {
            Some("Batang")
        } else if low.contains("dotum") || low.contains("gulim") || low.contains("hygothic") || low.contains("hygoth") {
            Some("Malgun Gothic")
        } else {
            None
        };
        let name = match alias {
            Some(a) if crate::fonts::family_exists(a) => a.to_string(),
            _ => crate::fonts::match_family(pdf_name),
        };
        let local_map = self.local.get_or_insert_with(|| crate::fonts::list_families().into_iter().filter_map(|f| f.local.map(|l| (f.name, l))).collect());
        let local = local_map.get(&name).cloned().unwrap_or_else(|| name.clone());
        let v = (name, local);
        self.cache.insert(pdf_name.to_string(), v.clone());
        v
    }
}

/// Text segments of a page: split at line changes and gaps wider than ~0.6 em.
pub(crate) fn page_segments(doc: &Doc, page: usize, fonts: &mut FontNames) -> Result<Vec<Seg>> {
    let g = doc.geom(page);
    let pg = doc.pdf().pages().get(page as i32).map_err(|e| anyhow!("페이지를 열 수 없음: {e:?}"))?;
    let tp = pg.text().map_err(|e| anyhow!("텍스트를 읽을 수 없음: {e:?}"))?;
    let mut segs: Vec<Seg> = Vec::new();
    let mut cur: Option<Seg> = None;
    let flush = |cur: &mut Option<Seg>, segs: &mut Vec<Seg>| {
        if let Some(mut s) = cur.take() {
            s.trim_end();
            if !s.spans.is_empty() {
                segs.push(s);
            }
        }
    };
    let mut font_cache: (String, String, String) = (String::new(), String::new(), String::new());
    for ch in tp.chars().iter() {
        let Some(c) = ch.unicode_char() else { continue };
        if c == '\r' || c == '\n' {
            flush(&mut cur, &mut segs);
            continue;
        }
        if c.is_control() && c != '\t' {
            continue;
        }
        let c = if c == '\t' || c == '\u{a0}' || c == '\u{3000}' { ' ' } else { c };
        if c == ' ' {
            if let Some(s) = cur.as_mut() {
                if !s.ends_space() {
                    let st = s.spans.last().map(|x| x.st.clone());
                    if let Some(st) = st {
                        s.push(' ', &st);
                    }
                }
            }
            continue;
        }
        let Ok(b) = ch.loose_bounds() else { continue };
        let r = g.rect_to_display([b.left().value, b.bottom().value, b.right().value, b.top().value]);
        if r[2] - r[0] <= 0.01 && r[3] - r[1] <= 0.01 {
            continue;
        }
        let size = ((ch.scaled_font_size().value * 2.0).round() / 2.0).max(1.0);
        let pdf_font = ch.font_name();
        if pdf_font != font_cache.0 {
            let (f, l) = fonts.get(&pdf_font);
            font_cache = (pdf_font.clone(), f, l);
        }
        let low = pdf_font.to_lowercase();
        let weight = ch.font_weight();
        let heavy = matches!(weight, Some(PdfFontWeight::Weight600 | PdfFontWeight::Weight700Bold | PdfFontWeight::Weight800 | PdfFontWeight::Weight900)) || matches!(weight, Some(PdfFontWeight::Custom(v)) if v >= 600);
        let bold = heavy || low.contains("bold") || low.contains("black") || low.contains("heavy") || ch.font_is_bold_reenforced();
        let italic = ch.font_is_italic() || low.contains("italic") || low.contains("oblique");
        let color = ch.fill_color().map(|c| [c.red(), c.green(), c.blue()]).unwrap_or([0, 0, 0]);
        let invisible = matches!(ch.render_mode(), Ok(PdfPageTextRenderMode::Invisible));
        let st = Style { size, bold, italic, color, font: font_cache.1.clone(), font_local: font_cache.2.clone() };
        if let Some(s) = cur.as_ref() {
            let hh = h(&r).min(h(&s.r));
            let new_line = (cy(&r) - cy(&s.r)).abs() > 0.5 * hh;
            let back = r[0] < s.r[2] - size.max(2.0);
            let gap = r[0] - s.r[2];
            if new_line || back || gap > 0.6 * size.max(s.size) || s.invisible != invisible {
                flush(&mut cur, &mut segs);
            } else if gap > 0.18 * size && !s.ends_space() {
                let s = cur.as_mut().unwrap();
                let last = s.spans.last().map(|x| x.st.clone()).unwrap_or_else(|| st.clone());
                s.push(' ', &last);
            }
        }
        match cur.as_mut() {
            Some(s) => {
                union(&mut s.r, &r);
                s.size = s.size.max(size);
                s.push(c, &st);
            }
            None => {
                cur = Some(Seg { r, spans: vec![Span { text: c.to_string(), st }], size, invisible });
            }
        }
    }
    flush(&mut cur, &mut segs);
    Ok(segs)
}

/// Rows: segments that overlap vertically, top to bottom, each sorted left to right.
pub(crate) fn rows_of(mut segs: Vec<Seg>) -> Vec<Vec<Seg>> {
    segs.sort_by(|a, b| cy(&a.r).partial_cmp(&cy(&b.r)).unwrap_or(std::cmp::Ordering::Equal));
    let mut rows: Vec<([f32; 4], Vec<Seg>)> = Vec::new();
    for s in segs {
        let n = rows.len();
        let hit = rows[n.saturating_sub(3)..].iter_mut().rev().find(|row| v_overlap(&s.r, &row.0) > 0.5 * h(&s.r).min(h(&row.0)));
        match hit {
            Some(row) => {
                union(&mut row.0, &s.r);
                row.1.push(s);
            }
            None => rows.push((s.r, vec![s])),
        }
    }
    rows.into_iter()
        .map(|(_, mut v)| {
            v.sort_by(|a, b| a.r[0].partial_cmp(&b.r[0]).unwrap_or(std::cmp::Ordering::Equal));
            v
        })
        .collect()
}

fn side(r: &[f32; 4], split: Option<f32>) -> u8 {
    match split {
        None => 0,
        Some(x) if r[0] < x - 2.0 && r[2] > x + 2.0 => 0,
        Some(x) if (r[0] + r[2]) / 2.0 < x => 1,
        Some(_) => 2,
    }
}

/// A row runs across the column gutter (a full-width line), rather than holding one line of
/// each column: a segment crosses the split, or the gap at the split is only a word gap.
pub(crate) fn row_straddles(row: &[Seg], x: f32) -> bool {
    if row.iter().any(|s| s.r[0] < x - 2.0 && s.r[2] > x + 2.0) {
        return true;
    }
    let left = row.iter().filter(|s| (s.r[0] + s.r[2]) / 2.0 < x).map(|s| s.r[2]).fold(f32::MIN, f32::max);
    let right = row.iter().filter(|s| (s.r[0] + s.r[2]) / 2.0 >= x).map(|s| s.r[0]).fold(f32::MAX, f32::min);
    let size = row.iter().map(|s| s.size).fold(0.0, f32::max);
    left > f32::MIN && right < f32::MAX && right - left < 1.5 * size
}

/// Lines: the segments of a row on the same side of the column split (segments ~10 em apart
/// also start a new line).
pub(crate) fn lines_of(rows: &[Vec<Seg>], split: Option<f32>) -> Vec<Line> {
    let mut out = Vec::new();
    for row in rows {
        let whole = split.map(|x| row_straddles(row, x)).unwrap_or(true);
        let mut cur: Option<(Line, u8)> = None;
        for s in row {
            let sd = if whole { 0 } else { side(&s.r, split) };
            match cur.as_mut() {
                Some((l, ls)) if *ls == sd && s.r[0] - l.r[2] < 10.0 * s.size.max(l.size()) && s.invisible == l.invisible() => {
                    union(&mut l.r, &s.r);
                    l.segs.push(s.clone());
                }
                _ => {
                    if let Some((l, _)) = cur.take() {
                        out.push(l);
                    }
                    cur = Some((Line { r: s.r, segs: vec![s.clone()] }, sd));
                }
            }
        }
        if let Some((l, _)) = cur {
            out.push(l);
        }
    }
    out
}

/// Split x of a two-column page, found from the rows of text.
pub(crate) fn column_split(rows: &[Vec<Seg>], pw: f32) -> Option<f32> {
    // pieces of each row: segments joined across word gaps (≤ 1.5 em)
    let rows: Vec<Vec<[f32; 4]>> = rows
        .iter()
        .filter(|r| r.iter().map(|s| s.text().chars().filter(|c| !c.is_whitespace()).count()).sum::<usize>() >= 3)
        .map(|r| {
            let mut out: Vec<[f32; 4]> = Vec::new();
            for s in r {
                match out.last_mut() {
                    Some(last) if s.r[0] - last[2] <= 1.5 * s.size => union(last, &s.r),
                    _ => out.push(s.r),
                }
            }
            out
        })
        .collect();
    if rows.len() < 8 {
        return None;
    }
    // short centred lines (titles, headings) are not evidence against a gutter
    let crosses = |p: &[f32; 4], x: f32| p[0] < x - 2.0 && p[2] > x + 2.0 && !((((p[0] + p[2]) / 2.0) - x).abs() < 0.1 * pw && w(p) < 0.4 * pw);
    let crossing = |x: f32| rows.iter().filter(|r| r.iter().any(|p| crosses(p, x))).count();
    let mut best: Option<(usize, f32)> = None;
    let mut x = pw * 0.3;
    while x <= pw * 0.7 {
        let c = crossing(x);
        if best.map(|b| c < b.0 || (c == b.0 && (x - pw / 2.0).abs() < (b.1 - pw / 2.0).abs())).unwrap_or(true) {
            best = Some((c, x));
        }
        x += 2.0;
    }
    let (c, x0) = best?;
    // centre of the gutter: the run of x positions with the same crossing count
    let (mut lo, mut hi) = (x0, x0);
    while lo - 1.0 > pw * 0.25 && crossing(lo - 1.0) == c {
        lo -= 1.0;
    }
    while hi + 1.0 < pw * 0.75 && crossing(hi + 1.0) == c {
        hi += 1.0;
    }
    let x = (lo + hi) / 2.0;
    if c * 4 > rows.len() {
        return None;
    }
    let mut lw = Vec::new();
    let mut rw = Vec::new();
    let mut paired = 0usize;
    for r in &rows {
        if r.iter().any(|p| p[0] < x - 2.0 && p[2] > x + 2.0) {
            continue;
        }
        let left: Vec<&[f32; 4]> = r.iter().filter(|p| p[2] <= x + 2.0).collect();
        let right: Vec<&[f32; 4]> = r.iter().filter(|p| p[0] >= x - 2.0).collect();
        if let (Some(a), Some(b)) = (left.first(), left.last()) {
            lw.push(b[2] - a[0]);
        }
        if let (Some(a), Some(b)) = (right.first(), right.last()) {
            rw.push(b[2] - a[0]);
        }
        if !left.is_empty() && !right.is_empty() {
            paired += 1;
        }
    }
    if lw.len() < 4 || rw.len() < 4 {
        return None;
    }
    let median = |v: &mut Vec<f32>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    // real text columns (not a two-column table) running side by side
    if median(&mut lw) < 0.25 * pw || median(&mut rw) < 0.25 * pw {
        return None;
    }
    // the columns run side by side
    if (paired as f32) < (0.3 * lw.len().min(rw.len()) as f32).max(3.0) {
        return None;
    }
    Some(x)
}

// ───────────────────────────── figures ─────────────────────────────

pub(crate) struct Figure {
    pub r: [f32; 4],
    pub png: Vec<u8>,
    pub px: (u32, u32),
}

struct Cand {
    r: [f32; 4],
    image: bool,
    complex: bool,
}

fn quad_rect(obj: &PdfPageObject) -> Option<[f32; 4]> {
    let b = obj.bounds().ok()?.to_rect();
    Some([b.left().value, b.bottom().value, b.right().value, b.top().value])
}

fn apply(m: &[f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn transform_rect(m: &[f32; 6], r: [f32; 4]) -> [f32; 4] {
    let pts = [apply(m, r[0], r[1]), apply(m, r[2], r[1]), apply(m, r[0], r[3]), apply(m, r[2], r[3])];
    let mut o = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y) in pts {
        o[0] = o[0].min(x);
        o[1] = o[1].min(y);
        o[2] = o[2].max(x);
        o[3] = o[3].max(y);
    }
    o
}

fn mat_mul(a: &[f32; 6], b: &[f32; 6]) -> [f32; 6] {
    // a then b
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn path_is_complex(obj: &PdfPageObject) -> bool {
    let Some(p) = obj.as_path_object() else { return false };
    let segs = p.segments();
    let n = segs.len().min(400);
    let mut last: Option<(f32, f32)> = None;
    for i in 0..n {
        let Ok(s) = segs.get(i) else { break };
        let (x, y) = (s.x().value, s.y().value);
        match s.segment_type() {
            PdfPathSegmentType::BezierTo => return true,
            PdfPathSegmentType::LineTo => {
                if let Some((lx, ly)) = last {
                    if (x - lx).abs() > 0.5 && (y - ly).abs() > 0.5 {
                        return true;
                    }
                }
            }
            _ => {}
        }
        last = Some((x, y));
    }
    false
}

fn visit(obj: PdfPageObject, m: &[f32; 6], depth: usize, out: &mut Vec<Cand>) {
    match obj.object_type() {
        PdfPageObjectType::Image => {
            if let Some(r) = quad_rect(&obj) {
                out.push(Cand { r: transform_rect(m, r), image: true, complex: true });
            }
        }
        PdfPageObjectType::Path | PdfPageObjectType::Shading => {
            if let Some(r) = quad_rect(&obj) {
                let complex = obj.object_type() == PdfPageObjectType::Shading || path_is_complex(&obj);
                out.push(Cand { r: transform_rect(m, r), image: false, complex });
            }
        }
        PdfPageObjectType::XObjectForm if depth < 4 => {
            if let Some(form) = obj.as_x_object_form_object() {
                let fm = form.matrix().map(|x| [x.a(), x.b(), x.c(), x.d(), x.e(), x.f()]).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                let mm = mat_mul(&fm, m);
                for j in 0..form.len() {
                    if let Ok(child) = form.get(j) {
                        visit(child, &mm, depth + 1, out);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Union-find over boxes that touch (with `gap`), using a coarse grid.
fn clusters(boxes: &[[f32; 4]], gap: f32) -> Vec<Vec<usize>> {
    let n = boxes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let cell = 48.0f32;
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = boxes[i];
        let (x0, y0, x1, y1) = (((r[0] - gap) / cell).floor() as i32, ((r[1] - gap) / cell).floor() as i32, ((r[2] + gap) / cell).floor() as i32, ((r[3] + gap) / cell).floor() as i32);
        for gx in x0..=x1.min(x0 + 200) {
            for gy in y0..=y1.min(y0 + 200) {
                let e = grid.entry((gx, gy)).or_default();
                for &j in e.iter() {
                    let q = boxes[j];
                    if r[0] - gap <= q[2] && q[0] <= r[2] + gap && r[1] - gap <= q[3] && q[1] <= r[3] + gap {
                        let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                        if a != b {
                            parent[a] = b;
                        }
                    }
                }
                e.push(i);
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    groups.into_values().collect()
}

/// Display rects of the figures on a page.
fn figure_rects(doc: &Doc, page: usize, lines: &[Line], visible_chars: usize, invisible_chars: usize) -> Result<Vec<[f32; 4]>> {
    let g = doc.geom(page);
    let (pw, ph) = g.display_size();
    let area = (pw * ph).max(1.0);
    let pg = doc.pdf().pages().get(page as i32).map_err(|e| anyhow!("페이지를 열 수 없음: {e:?}"))?;
    let mut cands = Vec::new();
    let ident = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for obj in pg.objects().iter() {
        visit(obj, &ident, 0, &mut cands);
    }
    // thin rules (axes, ticks, table rules) only connect and extend figures
    let ph_ = ph;
    let cands: Vec<(Cand, bool)> = cands
        .into_iter()
        .map(|c| Cand { r: g.rect_to_display(c.r), ..c })
        .filter_map(|c| {
            let (cw, chh) = (w(&c.r), h(&c.r));
            if c.image {
                (cw >= 6.0 && chh >= 6.0).then_some((c, false))
            } else if cw < 2.5 || chh < 2.5 {
                (cw < 0.9 * pw && chh < 0.9 * ph_).then_some((c, true))
            } else {
                // page-size backgrounds are not figures
                (cw * chh < 0.6 * area).then_some((c, false))
            }
        })
        .collect();
    let boxes: Vec<[f32; 4]> = cands.iter().map(|c| c.0.r).collect();
    let mut regions: Vec<[f32; 4]> = Vec::new();
    for grp in clusters(&boxes, 5.0) {
        let mut r = boxes[grp[0]];
        let mut image = false;
        let mut complex = 0usize;
        let mut thick = 0usize;
        let mut thick_with_text = 0usize;
        for &i in &grp {
            union(&mut r, &boxes[i]);
            let (c, is_thin) = &cands[i];
            image |= c.image;
            if c.complex {
                complex += 1;
            }
            if !c.image && !*is_thin {
                thick += 1;
                let b = c.r;
                // filled boxes with text in them are shaded table cells or callouts, not bars
                if lines.iter().any(|l| {
                    let (x, y) = ((l.r[0] + l.r[2]) / 2.0, cy(&l.r));
                    x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]
                }) {
                    thick_with_text += 1;
                }
            }
        }
        let ra = w(&r) * h(&r);
        let big_enough = ra >= 0.01 * area && w(&r).min(h(&r)) >= 24.0;
        let ok = image || (complex >= 2 && big_enough) || (thick >= 3 && thick_with_text * 5 <= thick && big_enough) || (thick >= 25 && ra >= 0.02 * area);
        if ok {
            regions.push(r);
        }
    }
    // merge overlapping regions
    loop {
        let mut merged = false;
        'outer: for i in 0..regions.len() {
            for j in i + 1..regions.len() {
                let (a, b) = (regions[i], regions[j]);
                if a[0] - 4.0 <= b[2] && b[0] <= a[2] + 4.0 && a[1] - 4.0 <= b[3] && b[1] <= a[3] + 4.0 {
                    let mut u = a;
                    union(&mut u, &b);
                    regions[i] = u;
                    regions.remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged {
            break;
        }
    }
    let limit = if visible_chars == 0 && invisible_chars == 0 {
        1.01 // a scan without text: keep the page picture
    } else if invisible_chars > visible_chars {
        0.5 // OCR layer over a scan: the text replaces the picture
    } else {
        0.6
    };
    Ok(regions
        .into_iter()
        .filter(|r| w(r) * h(r) <= limit * area)
        .map(|r| [(r[0] - 1.5).max(0.0), (r[1] - 1.5).max(0.0), (r[2] + 1.5).min(pw), (r[3] + 1.5).min(ph)])
        .collect())
}

/// Short labels next to a figure (tick labels, axis titles, legends) are part of it.
fn absorb_labels(rects: &mut [[f32; 4]], lines: &[Line], body: f32, split: Option<f32>) {
    let is_label = |l: &Line| -> bool {
        let t = l.text();
        let t = t.trim();
        let chars: Vec<char> = t.chars().filter(|c| !c.is_whitespace()).collect();
        if chars.is_empty() || chars.len() > 24 {
            return false;
        }
        let low = t.to_lowercase();
        if ["fig", "table", "scheme", "chart", "그림", "표 ", "사진"].iter().any(|k| low.starts_with(k)) {
            return false;
        }
        let numeric = chars.iter().filter(|c| c.is_ascii_digit() || ".,-+%−".contains(**c)).count() * 2 >= chars.len();
        let words = t.split_whitespace().count();
        numeric || (l.size() < body * 0.95 && words <= 3 && !t.ends_with('.') && !t.ends_with(':'))
    };
    for _ in 0..2 {
        for r in rects.iter_mut() {
            let rs = side(r, split);
            for l in lines {
                if split.is_some() && rs != 0 && side(&l.r, split) != rs {
                    continue;
                }
                let near = l.r[0] < r[2] + 20.0 && l.r[2] > r[0] - 20.0 && l.r[1] < r[3] + 14.0 && l.r[3] > r[1] - 14.0;
                let inside = l.r[0] >= r[0] - 1.0 && l.r[2] <= r[2] + 1.0 && l.r[1] >= r[1] - 1.0 && l.r[3] <= r[3] + 1.0;
                if near && !inside && is_label(l) {
                    union(r, &l.r);
                }
            }
        }
    }
}

pub(crate) fn rgba_to_rgb_png(img: &Rgba) -> Result<Vec<u8>> {
    let mut rgb = Vec::with_capacity((img.width * img.height * 3) as usize);
    for px in img.data.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header()?;
        w.write_image_data(&rgb)?;
    }
    Ok(out)
}

pub(crate) fn crop(full: &Rgba, scale: f32, r: [f32; 4]) -> Rgba {
    let x0 = ((r[0] * scale).floor().max(0.0) as u32).min(full.width.saturating_sub(1));
    let y0 = ((r[1] * scale).floor().max(0.0) as u32).min(full.height.saturating_sub(1));
    let x1 = ((r[2] * scale).ceil() as u32).clamp(x0 + 1, full.width);
    let y1 = ((r[3] * scale).ceil() as u32).clamp(y0 + 1, full.height);
    let (cw, chh) = (x1 - x0, y1 - y0);
    let mut data = Vec::with_capacity((cw * chh * 4) as usize);
    for y in y0..y1 {
        let start = ((y * full.width + x0) * 4) as usize;
        data.extend_from_slice(&full.data[start..start + (cw * 4) as usize]);
    }
    Rgba { data, width: cw, height: chh }
}

fn render_figures(doc: &Doc, page: usize, rects: &[[f32; 4]]) -> Result<Vec<Figure>> {
    if rects.is_empty() {
        return Ok(Vec::new());
    }
    let (pw, ph) = doc.geom(page).display_size();
    let big = rects.iter().any(|r| w(r) * h(r) > 0.4 * pw * ph);
    let dpi = if big { 120.0 } else { 150.0 };
    let scale = (dpi / 72.0f32).min(2600.0 / pw.max(ph).max(1.0));
    let full = crate::render::render_rgba(doc, page, scale, true)?;
    let s = full.width as f32 / pw.max(1.0);
    rects
        .iter()
        .map(|&r| {
            let img = crop(&full, s, r);
            Ok(Figure { r, px: (img.width, img.height), png: rgba_to_rgb_png(&img)? })
        })
        .collect()
}

// ───────────────────────────── reading order ─────────────────────────────

pub(crate) enum Item {
    Line { line: Line, col: [f32; 2] },
    Figure(Figure),
}

impl Item {
    fn rect(&self) -> [f32; 4] {
        match self {
            Item::Line { line, .. } => line.r,
            Item::Figure(f) => f.r,
        }
    }
}

fn reading_order(lines: Vec<Line>, figs: Vec<Figure>, split: Option<f32>) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for l in lines {
        items.push(Item::Line { line: l, col: [0.0, 0.0] });
    }
    for f in figs {
        items.push(Item::Figure(f));
    }
    items.sort_by(|a, b| {
        let (ra, rb) = (a.rect(), b.rect());
        if v_overlap(&ra, &rb) > 0.5 * h(&ra).min(h(&rb)) {
            ra[0].partial_cmp(&rb[0]).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            ra[1].partial_cmp(&rb[1]).unwrap_or(std::cmp::Ordering::Equal)
        }
    });
    let ordered: Vec<(Item, u8)> = match split {
        None => items.into_iter().map(|i| (i, 0)).collect(),
        Some(x) => {
            let mut out = Vec::new();
            let mut left: Vec<Item> = Vec::new();
            let mut right: Vec<Item> = Vec::new();
            for it in items {
                let r = it.rect();
                if r[0] < x - 2.0 && r[2] > x + 2.0 {
                    out.extend(left.drain(..).map(|i| (i, 1)));
                    out.extend(right.drain(..).map(|i| (i, 2)));
                    out.push((it, 0));
                } else if r[2] <= x + 2.0 || (r[0] + r[2]) / 2.0 < x {
                    left.push(it);
                } else {
                    right.push(it);
                }
            }
            out.extend(left.drain(..).map(|i| (i, 1)));
            out.extend(right.drain(..).map(|i| (i, 2)));
            out
        }
    };
    // column bounds for every line: the extent of the lines in the same column group
    let mut bounds: HashMap<u8, [f32; 2]> = HashMap::new();
    for (it, g) in &ordered {
        if let Item::Line { line, .. } = it {
            let e = bounds.entry(*g).or_insert([f32::MAX, f32::MIN]);
            e[0] = e[0].min(line.r[0]);
            e[1] = e[1].max(line.r[2]);
        }
    }
    ordered
        .into_iter()
        .map(|(it, g)| match it {
            Item::Line { line, .. } => {
                let mut col = bounds.get(&g).copied().unwrap_or([line.r[0], line.r[2]]);
                if g == 0 {
                    if let (Some(l), Some(r)) = (bounds.get(&1), bounds.get(&2)) {
                        col = [col[0].min(l[0]), col[1].max(r[1])];
                    }
                }
                Item::Line { line, col }
            }
            other => other,
        })
        .collect()
}

// ───────────────────────────── paragraphs ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug)]
pub(crate) enum Piece {
    Text(Span),
    Tab,
}

#[derive(Clone, Debug)]
pub(crate) struct Para {
    pub pieces: Vec<Piece>,
    pub align: Align,
    /// left indent (pt)
    pub left: f32,
    /// first-line indent relative to `left` (pt, negative = hanging)
    pub first: f32,
    pub space_before: f32,
    pub heading: u8,
    pub page_break: bool,
    pub size: f32,
    /// tab stops (pt from the paragraph's column left)
    pub tabs: Vec<f32>,
}

pub(crate) enum Block {
    Para(Para),
    Figure { png: Vec<u8>, px: (u32, u32), w: f32, h: f32, align: Align, page_break: bool },
}

pub(crate) struct Flow {
    pub blocks: Vec<Block>,
    /// first page size (pt)
    pub page: (f32, f32),
    /// left, top, right, bottom (pt)
    pub margins: [f32; 4],
    /// line pitch / font size of the body text
    pub line_ratio: f32,
    pub title: String,
}

fn is_bullet_start(t: &str) -> bool {
    let t = t.trim_start();
    let Some(c) = t.chars().next() else { return false };
    if "•·∙◦▪▫■□◆◇○●◎※–—*➢►▶✓✔☐☑①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬⑭⑮㉠㉡㉢㉣㉤㉮㉯㉰㉱㉲".contains(c) {
        return true;
    }
    if c == '-' {
        return t.chars().nth(1).map(|x| x == ' ').unwrap_or(false);
    }
    // 1. 1) (1) a. a) 가. 가) Ⅰ.
    let chars: Vec<char> = t.trim_start_matches('(').chars().take(6).collect();
    let mut n = 0;
    for (i, &c) in chars.iter().enumerate() {
        let mark = c.is_ascii_digit() || (n == 0 && (c.is_ascii_alphabetic() || ('가'..='힣').contains(&c))) || ('Ⅰ'..='Ⅻ').contains(&c);
        if mark {
            n += 1;
            continue;
        }
        let next_space = chars.get(i + 1).map(|x| x.is_whitespace()).unwrap_or(true);
        return n > 0 && n <= 3 && (c == '.' || c == ')') && next_space;
    }
    false
}

fn is_cjk_ideo(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
}

/// (centred, right-aligned, full width, centred or full width)
fn line_class(l: &Line, col: [f32; 2]) -> (bool, bool, bool, bool) {
    let cw = (col[1] - col[0]).max(1.0);
    let lg = l.r[0] - col[0];
    let rg = col[1] - l.r[2];
    let size = l.size();
    let loose = (lg - rg).abs() < (0.06 * cw).max(2.0 * size);
    let center = loose && lg > 0.08 * cw;
    let right = rg < 0.03 * cw && lg > 0.25 * cw;
    let full = rg < 0.05 * cw && lg < 0.05 * cw;
    (center, right, full, loose)
}

struct ParaAcc {
    lines: Vec<(Line, [f32; 2])>,
    pieces: Vec<Piece>,
    page_break: bool,
    space_before: f32,
    tabs: Vec<f32>,
}

impl ParaAcc {
    fn last(&self) -> &(Line, [f32; 2]) {
        self.lines.last().unwrap()
    }
}

fn append_text(pieces: &mut Vec<Piece>, spans: Vec<Span>, join: Option<&str>) {
    let mut first = true;
    for mut sp in spans {
        if first {
            first = false;
            if let Some(j) = join {
                // join with the previous text
                if let Some(Piece::Text(prev)) = pieces.last_mut() {
                    if j == "-" {
                        if prev.text.ends_with('-') {
                            prev.text.pop();
                        }
                    } else if !j.is_empty() && !prev.text.ends_with(' ') && !sp.text.starts_with(' ') {
                        prev.text.push_str(j);
                    }
                }
            }
        }
        match pieces.last_mut() {
            Some(Piece::Text(prev)) if prev.st == sp.st => prev.text.push_str(&sp.text),
            _ => {
                if sp.text.is_empty() {
                    continue;
                }
                let t = std::mem::take(&mut sp.text);
                pieces.push(Piece::Text(Span { text: t, st: sp.st }));
            }
        }
    }
}

fn finish_para(acc: ParaAcc, body: f32) -> Para {
    let (first_line, col) = &acc.lines[0];
    let size = first_line.size();
    let cw = (col[1] - col[0]).max(1.0);
    let classes: Vec<(bool, bool, bool, bool)> = acc.lines.iter().map(|(l, c)| line_class(l, *c)).collect();
    let n = acc.lines.len();
    let align = if classes.iter().all(|c| c.3) && classes.iter().any(|c| c.0) {
        Align::Center
    } else if classes[0].1 && n == 1 {
        Align::Right
    } else if n >= 3 && classes[..n - 1].iter().filter(|c| c.2).count() * 10 >= (n - 1) * 6 {
        Align::Justify
    } else {
        Align::Left
    };
    let (mut left, mut first) = (0.0, 0.0);
    if matches!(align, Align::Left | Align::Justify) {
        let fl = (first_line.r[0] - col[0]).max(0.0);
        let cont = if n >= 2 { (acc.lines[1].0.r[0] - acc.lines[1].1[0]).max(0.0) } else { fl };
        left = cont.min(0.5 * cw);
        first = (fl - left).clamp(-left, 0.5 * cw);
        if first.abs() < 1.5 {
            first = 0.0;
        }
        if left < 1.5 {
            left = 0.0;
        }
    }
    let heading = if size >= body * 1.5 && n <= 3 {
        1
    } else if size >= body * 1.2 && n <= 3 {
        2
    } else {
        0
    };
    let mut tabs = acc.tabs;
    tabs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    tabs.dedup_by(|a, b| (*a - *b).abs() < 2.0);
    Para { pieces: acc.pieces, align, left, first, space_before: acc.space_before, heading, page_break: acc.page_break, size, tabs }
}

fn looks_like_page_number(t: &str) -> bool {
    let low = t.to_lowercase();
    let mut s = low.replace("page", "").replace("페이지", "").replace("쪽", "").replace("of", "");
    s.retain(|c| !c.is_whitespace() && !"-–—()[]|/.p".contains(c));
    !s.is_empty() && s.len() <= 6 && s.chars().all(|c| c.is_ascii_digit())
}

/// Lines repeated near the top or bottom of most pages (running heads, page numbers).
fn running_lines(pages: &[(usize, f32, f32, Vec<Line>)]) -> std::collections::HashSet<(usize, usize)> {
    let norm = |s: &str| -> String { s.chars().filter(|c| !c.is_whitespace()).map(|c| if c.is_ascii_digit() { '#' } else { c }).collect() };
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut marks = std::collections::HashSet::new();
    let edge = |l: &Line, ph: f32| l.r[3] < ph * 0.12 || l.r[1] > ph * 0.9;
    for (_, _, ph, lines) in pages {
        let mut seen = std::collections::HashSet::new();
        for l in lines.iter().filter(|l| edge(l, *ph)) {
            let k = norm(&l.text());
            if !k.is_empty() && seen.insert(k.clone()) {
                *counts.entry(k).or_default() += 1;
            }
        }
    }
    let need = (pages.len() / 2).max(2);
    for (pi, (_, _, ph, lines)) in pages.iter().enumerate() {
        for (li, l) in lines.iter().enumerate() {
            if !edge(l, *ph) {
                continue;
            }
            let t = l.text();
            let k = norm(&t);
            let page_no = looks_like_page_number(&t);
            if page_no || (pages.len() >= 2 && counts.get(&k).copied().unwrap_or(0) >= need) {
                marks.insert((pi, li));
            }
        }
    }
    marks
}

pub(crate) fn build_flow(doc: &Doc, opts: &ConvertOpts, progress: Progress) -> Result<Flow> {
    check_pages(doc, opts)?;
    let mut fonts = FontNames::default();
    let total = opts.pages.len();
    // 1. text lines of every page
    let mut pages: Vec<(usize, f32, f32, Vec<Line>)> = Vec::new();
    let mut splits: Vec<Option<f32>> = Vec::new();
    for (i, &p) in opts.pages.iter().enumerate() {
        progress(i, total * 2);
        let (pw, ph) = doc.geom(p).display_size();
        let segs = page_segments(doc, p, &mut fonts)?;
        let rows = rows_of(segs);
        let split = column_split(&rows, pw);
        splits.push(split);
        pages.push((p, pw, ph, lines_of(&rows, split)));
    }
    // body size: the most common size by characters
    let mut hist: HashMap<i32, usize> = HashMap::new();
    for (_, _, _, lines) in &pages {
        for l in lines {
            for s in &l.segs {
                for sp in &s.spans {
                    *hist.entry((sp.st.size * 2.0).round() as i32).or_default() += sp.text.chars().filter(|c| !c.is_whitespace()).count();
                }
            }
        }
    }
    let body = hist.iter().max_by_key(|(_, n)| **n).map(|(k, _)| *k as f32 / 2.0).unwrap_or(10.0).max(4.0);
    let skip = if opts.skip_headers { running_lines(&pages) } else { Default::default() };

    // 2. margins from the text and figure extents
    let (fw, fh) = (pages[0].1, pages[0].2);
    let mut ext = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut pitches: Vec<f32> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    for (pi, (p, _pw, _ph, lines)) in pages.into_iter().enumerate() {
        let split = splits[pi];
        progress(total + pi, total * 2);
        let visible = lines.iter().filter(|l| !l.invisible()).map(|l| l.text().len()).sum::<usize>();
        let invisible = lines.iter().filter(|l| l.invisible()).map(|l| l.text().len()).sum::<usize>();
        let lines: Vec<Line> = lines.into_iter().enumerate().filter(|(li, _)| !skip.contains(&(pi, *li))).map(|(_, l)| l).collect();
        let figs = if opts.images {
            let mut rects = figure_rects(doc, p, &lines, visible, invisible)?;
            absorb_labels(&mut rects, &lines, body, split);
            render_figures(doc, p, &rects)?
        } else {
            Vec::new()
        };
        // text drawn inside a figure is part of the picture
        let lines: Vec<Line> = lines
            .into_iter()
            .filter(|l| {
                let (x, y) = ((l.r[0] + l.r[2]) / 2.0, cy(&l.r));
                !figs.iter().any(|f| x >= f.r[0] && x <= f.r[2] && y >= f.r[1] && y <= f.r[3])
            })
            .collect();
        for l in &lines {
            union(&mut ext, &l.r);
        }
        for f in &figs {
            union(&mut ext, &f.r);
        }
        let items = reading_order(lines, figs, split);
        let mut pending_break = opts.page_breaks && pi > 0;
        let mut acc: Option<ParaAcc> = None;
        let mut prev_bottom: Option<f32> = None;
        for it in items {
            match it {
                Item::Figure(f) => {
                    if let Some(a) = acc.take() {
                        blocks.push(Block::Para(finish_para(a, body)));
                    }
                    let (fw2, fh2) = (w(&f.r), h(&f.r));
                    blocks.push(Block::Figure { png: f.png, px: f.px, w: fw2, h: fh2, align: Align::Center, page_break: std::mem::take(&mut pending_break) });
                    prev_bottom = Some(f.r[3]);
                }
                Item::Line { line, col } => {
                    let size = line.size();
                    let mut cont: Option<&str> = None; // Some(join) when the line continues the paragraph
                    if let Some(a) = acc.as_ref() {
                        let (prev, pcol) = a.last();
                        let psize = prev.size();
                        let same_col = (pcol[0] - col[0]).abs() < 1.0 && (pcol[1] - col[1]).abs() < 1.0;
                        let ov = v_overlap(&prev.r, &line.r);
                        if same_col && ov > 0.5 * h(&prev.r).min(h(&line.r)) {
                            cont = Some("\t");
                        } else {
                            let gap = line.r[1] - prev.r[3];
                            let pclass = line_class(prev, *pcol);
                            let lclass = line_class(&line, col);
                            let cw = (col[1] - col[0]).max(1.0);
                            let prev_short = pcol[1] - prev.r[2] > (0.12 * cw).max(3.0 * psize);
                            let size_jump = (size - psize).abs() > 0.15 * size.max(psize);
                            let bold_change = prev.all_bold() != line.all_bold();
                            let new_col = !same_col;
                            let gap_ok = if new_col { line.r[1] < prev.r[1] } else { gap <= 0.6 * size.max(psize) && gap > -0.5 * size };
                            let centered = (pclass.3 && lclass.0) || (pclass.0 && lclass.3);
                            let indent_ok = centered || if a.lines.len() >= 2 {
                                let cont_left = a.lines[1].0.r[0] - a.lines[1].1[0];
                                ((line.r[0] - col[0]) - cont_left).abs() <= size.max(4.0)
                            } else {
                                (line.r[0] - col[0]) <= (prev.r[0] - pcol[0]) + 3.0 * size
                            };
                            let joinable = gap_ok && !size_jump && !bold_change && indent_ok && !is_bullet_start(&line.text()) && (centered || !prev_short) && (!new_col || !prev_short);
                            if joinable {
                                let pt = prev.text();
                                let lt = line.text();
                                let pc = pt.trim_end().chars().last().unwrap_or(' ');
                                let pc2 = pt.trim_end().chars().rev().nth(1).unwrap_or(' ');
                                let lc = lt.trim_start().chars().next().unwrap_or(' ');
                                let join = if pc == '-' && pc2.is_alphabetic() && lc.is_lowercase() {
                                    "-"
                                } else if is_cjk_ideo(pc) || is_cjk_ideo(lc) {
                                    ""
                                } else {
                                    " "
                                };
                                cont = Some(join);
                                if !new_col {
                                    pitches.push((line.r[3] - prev.r[3]) / size.max(1.0));
                                }
                            }
                        }
                    }
                    match cont {
                        Some(join) => {
                            let a = acc.as_mut().unwrap();
                            let tabs = !is_text_run(&line.segs, col);
                            if join == "\t" {
                                a.pieces.push(Piece::Tab);
                                a.tabs.push((line.r[0] - col[0]).max(0.0));
                                if tabs {
                                    a.tabs.extend(line.tab_stops(col[0]));
                                }
                                append_text(&mut a.pieces, line.spans(tabs), None);
                            } else {
                                append_text(&mut a.pieces, line.spans(tabs), Some(join));
                            }
                            a.lines.push((line, col));
                        }
                        None => {
                            if let Some(a) = acc.take() {
                                blocks.push(Block::Para(finish_para(a, body)));
                            }
                            let gap = prev_bottom.map(|b| line.r[1] - b).unwrap_or(0.0);
                            let space_before = (gap - 0.35 * size).clamp(0.0, 36.0);
                            let mut pieces = Vec::new();
                            let tabbed = !is_text_run(&line.segs, col);
                            append_text(&mut pieces, line.spans(tabbed), None);
                            let tabs = if tabbed { line.tab_stops(col[0]) } else { Vec::new() };
                            prev_bottom = Some(line.r[3]);
                            acc = Some(ParaAcc { lines: vec![(line, col)], pieces, page_break: std::mem::take(&mut pending_break), space_before, tabs });
                            continue;
                        }
                    }
                    prev_bottom = Some(acc.as_ref().unwrap().last().0.r[3]);
                }
            }
        }
        if let Some(a) = acc.take() {
            blocks.push(Block::Para(finish_para(a, body)));
        }
        if pending_break {
            // an empty page: keep the page break with an empty paragraph
            blocks.push(Block::Para(Para { pieces: Vec::new(), align: Align::Left, left: 0.0, first: 0.0, space_before: 0.0, heading: 0, page_break: true, size: body, tabs: Vec::new() }));
        }
    }
    progress(total * 2, total * 2);
    let margins = if ext[0] < ext[2] {
        [ext[0].clamp(18.0, 90.0), ext[1].clamp(18.0, 90.0), (fw - ext[2]).clamp(18.0, 90.0), (fh - ext[3]).clamp(18.0, 90.0)]
    } else {
        [56.7, 56.7, 56.7, 56.7]
    };
    pitches.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let line_ratio = if pitches.is_empty() { 1.4 } else { pitches[pitches.len() / 2].clamp(1.0, 2.0) };
    let title = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string();
    Ok(Flow { blocks, page: (fw, fh), margins, line_ratio, title })
}

/// XML text escaping (control characters are dropped).
pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => o.push(c),
        }
    }
    o
}

/// Debug dump of the layout analysis of a page.
pub fn debug_page(doc: &Doc, page: usize) -> Result<String> {
    let mut fonts = FontNames::default();
    let (pw, _) = doc.geom(page).display_size();
    let rows = rows_of(page_segments(doc, page, &mut fonts)?);
    let split = column_split(&rows, pw);
    let lines = lines_of(&rows, split);
    let mut out = format!("split {split:?}\n");
    for it in reading_order(lines, Vec::new(), split) {
        if let Item::Line { line, col } = it {
            out.push_str(&format!("{:?} col {:?} side {} | {}\n", line.r.map(|v| v.round()), col.map(|v| v.round()), side(&line.r, split), line.text().chars().take(60).collect::<String>()));
        }
    }
    Ok(out)
}

pub fn debug_rows(doc: &Doc, page: usize, y0: f32, y1: f32) -> Result<String> {
    let mut fonts = FontNames::default();
    let rows = rows_of(page_segments(doc, page, &mut fonts)?);
    let mut out = String::new();
    for r in rows {
        if r.iter().any(|s| s.r[1] >= y0 && s.r[1] <= y1) {
            for s in &r {
                out.push_str(&format!("  {:?} size {} inv {} | {}\n", s.r.map(|v| (v * 10.0).round() / 10.0), s.size, s.invisible, s.text()));
            }
            out.push_str("--\n");
        }
    }
    Ok(out)
}

pub fn debug_figs(doc: &Doc, page: usize) -> Result<String> {
    let g = doc.geom(page);
    let pg = doc.pdf().pages().get(page as i32).map_err(|e| anyhow!("{e:?}"))?;
    let mut cands = Vec::new();
    for obj in pg.objects().iter() {
        visit(obj, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut cands);
    }
    let mut out = String::new();
    for c in &cands {
        out.push_str(&format!("cand {:?} img {} cx {}\n", g.rect_to_display(c.r).map(|v| v.round()), c.image, c.complex));
    }
    let mut fonts = FontNames::default();
    let lines = lines_of(&rows_of(page_segments(doc, page, &mut fonts)?), None);
    out.push_str(&format!("regions {:?}\n", figure_rects(doc, page, &lines, 100, 0)?));
    Ok(out)
}
