use crate::doc::Doc;
use anyhow::{anyhow, Result};
use serde::Serialize;
use std::sync::Arc;

#[derive(Serialize, Clone, Default)]
pub struct PageText {
    /// One entry per PDFium character (generated spaces/line breaks included).
    pub chars: Vec<String>,
    /// Display-space boxes, 4 numbers per char: left, top, right, bottom.
    pub boxes: Vec<f32>,
    /// Scaled font size per char (points); not sent to the UI.
    #[serde(skip)]
    pub sizes: Vec<f32>,
}

impl PageText {
    pub fn len(&self) -> usize {
        self.chars.len()
    }
    pub fn rect(&self, i: usize) -> [f32; 4] {
        [self.boxes[i * 4], self.boxes[i * 4 + 1], self.boxes[i * 4 + 2], self.boxes[i * 4 + 3]]
    }
    pub fn is_empty_box(&self, i: usize) -> bool {
        let r = self.rect(i);
        (r[2] - r[0]).abs() < 0.01 && (r[3] - r[1]).abs() < 0.01
    }
    pub fn text_range(&self, start: usize, end: usize) -> String {
        let end = end.min(self.chars.len());
        let mut s = String::new();
        for i in start.min(end)..end {
            s.push_str(&self.chars[i]);
        }
        s.replace("\r\n", "\n").replace('\r', "\n")
    }
    pub fn all_text(&self) -> String {
        self.text_range(0, self.chars.len())
    }
    /// Merge char boxes of a range into one rect per text line.
    pub fn line_rects(&self, start: usize, end: usize) -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        for i in start..end.min(self.chars.len()) {
            if self.is_empty_box(i) {
                continue;
            }
            let r = self.rect(i);
            if let Some(last) = out.last_mut() {
                let lh = (last[3] - last[1]).max(0.1);
                let h = (r[3] - r[1]).max(0.1);
                let same_line = (((last[1] + last[3]) / 2.0) - ((r[1] + r[3]) / 2.0)).abs() < 0.5 * lh.min(h)
                    && r[0] >= last[0] - h * 0.5
                    && r[0] <= last[2] + h * 3.0;
                if same_line {
                    last[0] = last[0].min(r[0]);
                    last[1] = last[1].min(r[1]);
                    last[2] = last[2].max(r[2]);
                    last[3] = last[3].max(r[3]);
                    continue;
                }
            }
            out.push(r);
        }
        out
    }
    /// Text whose char boxes intersect any of the given display rects.
    pub fn text_in_rects(&self, rects: &[[f32; 4]]) -> String {
        let mut s = String::new();
        for i in 0..self.chars.len() {
            let r = self.rect(i);
            let cx = (r[0] + r[2]) / 2.0;
            let cy = (r[1] + r[3]) / 2.0;
            let inside = rects.iter().any(|q| cx >= q[0] && cx <= q[2] && cy >= q[1] && cy <= q[3]);
            if inside || (self.is_empty_box(i) && !s.is_empty() && i + 1 < self.chars.len()) {
                if self.is_empty_box(i) {
                    // keep generated spaces only between selected chars
                    let nr = self.rect(i + 1);
                    let ncx = (nr[0] + nr[2]) / 2.0;
                    let ncy = (nr[1] + nr[3]) / 2.0;
                    if !rects.iter().any(|q| ncx >= q[0] && ncx <= q[2] && ncy >= q[1] && ncy <= q[3]) {
                        continue;
                    }
                }
                s.push_str(&self.chars[i]);
            }
        }
        s.replace("\r\n", " ").replace('\r', " ").replace('\n', " ").trim().to_string()
    }
}

pub fn page_text(doc: &mut Doc, page: usize) -> Result<Arc<PageText>> {
    doc.check_page(page)?;
    if let Some(t) = doc.text_cache.get(&page) {
        return Ok(t.clone());
    }
    let g = doc.geom(page);
    let p = doc.pdf().pages().get(page as i32).map_err(|e| anyhow!("페이지 로드 실패: {e:?}"))?;
    let text = p.text().map_err(|e| anyhow!("텍스트 추출 실패: {e:?}"))?;
    let mut out = PageText::default();
    for ch in text.chars().iter() {
        let s = ch.unicode_string().unwrap_or_else(|| "\u{FFFD}".to_string());
        let (bx, size) = match ch.loose_bounds() {
            Ok(r) => {
                let d = g.rect_to_display([r.left().value, r.bottom().value, r.right().value, r.top().value]);
                (d, ch.scaled_font_size().value)
            }
            Err(_) => ([0.0; 4], 0.0),
        };
        out.chars.push(s);
        out.boxes.extend_from_slice(&bx);
        out.sizes.push(size);
    }
    let t = Arc::new(out);
    doc.text_cache.insert(page, t.clone());
    Ok(t)
}

#[derive(Serialize, Clone)]
pub struct SearchHit {
    pub page: usize,
    pub start: usize,
    pub end: usize,
    pub rects: Vec<[f32; 4]>,
    pub context: String,
}

fn fold(s: &str, case_sensitive: bool) -> String {
    if case_sensitive {
        s.to_string()
    } else {
        s.to_lowercase()
    }
}

/// Search pages [from, to) for `query`.
pub fn search(doc: &mut Doc, query: &str, case_sensitive: bool, whole_word: bool, from: usize, to: usize) -> Result<Vec<SearchHit>> {
    let q: Vec<char> = fold(query.trim(), case_sensitive).chars().collect();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    for page in from..to.min(doc.page_count()) {
        let t = page_text(doc, page)?;
        // Build a flat char vector with a back-map into PDFium char indices.
        let mut flat: Vec<char> = Vec::new();
        let mut map: Vec<usize> = Vec::new();
        for (i, s) in t.chars.iter().enumerate() {
            let s = if s == "\r" || s == "\n" || s == "\r\n" { " ".to_string() } else { fold(s, case_sensitive) };
            for c in s.chars() {
                flat.push(c);
                map.push(i);
            }
        }
        // Collapse runs of whitespace in the query matching: treat any whitespace equal.
        let n = q.len();
        let mut i = 0;
        while i + n <= flat.len() {
            let mut ok = true;
            for k in 0..n {
                let a = flat[i + k];
                let b = q[k];
                if !(a == b || (a.is_whitespace() && b.is_whitespace())) {
                    ok = false;
                    break;
                }
            }
            if ok && whole_word {
                let before = if i == 0 { None } else { Some(flat[i - 1]) };
                let after = flat.get(i + n).copied();
                if before.map(|c| c.is_alphanumeric()).unwrap_or(false) || after.map(|c| c.is_alphanumeric()).unwrap_or(false) {
                    ok = false;
                }
            }
            if ok {
                let start = map[i];
                let end = map[i + n - 1] + 1;
                let cs = start.saturating_sub(20);
                let ce = (end + 30).min(t.len());
                let context = t.text_range(cs, ce).replace('\n', " ");
                hits.push(SearchHit { page, start, end, rects: t.line_rects(start, end), context });
                i += n;
            } else {
                i += 1;
            }
        }
    }
    Ok(hits)
}

/// Plain text of the given pages, separated by page markers.
pub fn pages_text(doc: &mut Doc, pages: &[usize], markers: bool) -> Result<String> {
    let mut s = String::new();
    for &p in pages {
        let t = page_text(doc, p)?;
        if markers {
            s.push_str(&format!("\n\n[페이지 {}]\n", p + 1));
        } else if !s.is_empty() {
            s.push_str("\n\n");
        }
        s.push_str(t.all_text().trim());
    }
    Ok(s.trim().to_string())
}
