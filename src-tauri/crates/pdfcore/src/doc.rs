//! Document state: lopdf is the editable model, PDFium renders the serialized bytes.

use crate::geom::{norm_rect, norm_rot, PageGeom};
use crate::util::*;
use anyhow::{anyhow, bail, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdfium_render::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const UNDO_LIMIT: usize = 30;
pub const UNDO_BYTES_LIMIT: usize = 800 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct PageInfo {
    pub id: ObjectId,
    pub media: [f32; 4],
    pub crop: [f32; 4],
    pub rot: i32,
    pub label: String,
}

#[derive(Serialize, Clone)]
pub struct PageMeta {
    pub w: f32,
    pub h: f32,
    pub rot: i32,
    pub label: String,
    pub rev: u64,
}

#[derive(Serialize, Clone)]
pub struct DocInfo {
    pub id: u32,
    pub name: String,
    pub path: Option<String>,
    pub pages: Vec<PageMeta>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub dirty: bool,
    pub view_rot: i32,
    pub version: String,
    pub was_encrypted: bool,
    pub file_size: u64,
    pub secured: bool,
}

pub enum Changed {
    All,
    Pages(Vec<usize>),
    None,
}

#[derive(Debug)]
pub enum OpenError {
    NeedPassword,
    WrongPassword,
    Other(anyhow::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NeedPassword => write!(f, "NEED_PASSWORD"),
            OpenError::WrongPassword => write!(f, "WRONG_PASSWORD"),
            OpenError::Other(e) => write!(f, "{e:#}"),
        }
    }
}

impl From<anyhow::Error> for OpenError {
    fn from(e: anyhow::Error) -> Self {
        OpenError::Other(e)
    }
}

struct Snap {
    bytes: Vec<u8>,
    label: String,
}

pub struct Doc {
    pub id: u32,
    pub path: Option<PathBuf>,
    pub name: String,
    pub lo: Document,
    pdfium: &'static Pdfium,
    pdf: Option<PdfDocument<'static>>,
    cur: Vec<u8>,
    pub pages: Vec<PageInfo>,
    pub page_rev: Vec<u64>,
    rev: u64,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    pub dirty: bool,
    pub view_rot: i32,
    pub text_cache: HashMap<usize, Arc<crate::text::PageText>>,
    pub was_encrypted: bool,
    /// password protection applied when saving
    pub security: Option<crate::security::Security>,
}

fn load_lopdf(bytes: &[u8], password: Option<&str>) -> Result<(Document, bool), OpenError> {
    let res = match password {
        Some(p) if !p.is_empty() => Document::load_mem_with_options(bytes, lopdf::LoadOptions::with_password(p)),
        _ => Document::load_mem(bytes),
    };
    match res {
        Ok(mut d) => {
            let was = d.was_encrypted() || d.is_encrypted();
            if d.is_encrypted() {
                if d.decrypt(password.unwrap_or("")).is_err() {
                    return Err(if password.is_some() { OpenError::WrongPassword } else { OpenError::NeedPassword });
                }
            }
            Ok((d, was))
        }
        Err(e) => {
            let msg = format!("{e}").to_lowercase();
            if msg.contains("password") || msg.contains("decrypt") || msg.contains("encrypt") {
                return Err(if password.map(|p| !p.is_empty()).unwrap_or(false) { OpenError::WrongPassword } else { OpenError::NeedPassword });
            }
            Err(OpenError::Other(anyhow!("{e}")))
        }
    }
}

impl Doc {
    pub fn open(pdfium: &'static Pdfium, id: u32, path: &Path, password: Option<&str>) -> Result<Doc, OpenError> {
        let bytes = std::fs::read(path).map_err(|e| OpenError::Other(anyhow!("파일을 읽을 수 없음: {e}")))?;
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "문서.pdf".into());
        Self::from_bytes(pdfium, id, bytes, name, Some(path.to_path_buf()), password)
    }

    pub fn from_bytes(pdfium: &'static Pdfium, id: u32, bytes: Vec<u8>, name: String, path: Option<PathBuf>, password: Option<&str>) -> Result<Doc, OpenError> {
        let (lo, was_encrypted, cur) = match load_lopdf(&bytes, password) {
            Ok((lo, was)) => {
                if was {
                    (lo, true, Vec::new())
                } else {
                    (lo, false, bytes)
                }
            }
            Err(OpenError::Other(_)) => {
                // Damaged file: let PDFium repair it, then parse the repaired copy.
                let repaired = {
                    let d = pdfium.load_pdf_from_byte_slice(&bytes, password).map_err(|e| match e {
                        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => OpenError::NeedPassword,
                        other => OpenError::Other(anyhow!("PDF를 열 수 없음: {other:?}")),
                    })?;
                    d.save_to_bytes().map_err(|e| OpenError::Other(anyhow!("PDF 복구 실패: {e:?}")))?
                };
                let (lo, _) = load_lopdf(&repaired, None)?;
                (lo, false, repaired)
            }
            Err(e) => return Err(e),
        };
        let mut doc = Doc {
            id,
            path,
            name,
            lo,
            pdfium,
            pdf: None,
            cur,
            pages: Vec::new(),
            page_rev: Vec::new(),
            rev: 1,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: false,
            view_rot: 0,
            text_cache: HashMap::new(),
            was_encrypted,
            security: None,
        };
        normalize(&mut doc.lo)?;
        if doc.cur.is_empty() {
            doc.cur = serialize(&mut doc.lo)?;
        }
        doc.reload_pdfium()?;
        doc.recompute_pages()?;
        doc.page_rev = vec![1; doc.pages.len()];
        Ok(doc)
    }

    pub fn from_lopdf(pdfium: &'static Pdfium, id: u32, mut lo: Document, name: String, path: Option<PathBuf>) -> Result<Doc> {
        normalize(&mut lo)?;
        let cur = serialize(&mut lo)?;
        let mut doc = Doc {
            id,
            path,
            name,
            lo,
            pdfium,
            pdf: None,
            cur,
            pages: Vec::new(),
            page_rev: Vec::new(),
            rev: 1,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: true,
            view_rot: 0,
            text_cache: HashMap::new(),
            was_encrypted: false,
            security: None,
        };
        doc.reload_pdfium()?;
        doc.recompute_pages()?;
        doc.page_rev = vec![1; doc.pages.len()];
        Ok(doc)
    }

    fn reload_pdfium(&mut self) -> Result<()> {
        self.pdf = None;
        let d = self
            .pdfium
            .load_pdf_from_byte_vec(self.cur.clone(), None)
            .map_err(|e| anyhow!("렌더링 엔진에서 문서를 열 수 없음: {e:?}"))?;
        self.pdf = Some(d);
        Ok(())
    }

    pub fn pdf(&self) -> &PdfDocument<'static> {
        self.pdf.as_ref().expect("pdfium document")
    }

    pub fn pdfium(&self) -> &'static Pdfium {
        self.pdfium
    }

    pub fn current_bytes(&self) -> &[u8] {
        &self.cur
    }

    fn recompute_pages(&mut self) -> Result<()> {
        self.pages = read_pages(&self.lo)?;
        Ok(())
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn geom(&self, page: usize) -> PageGeom {
        let p = &self.pages[page];
        PageGeom { crop: p.crop, rot: norm_rot((p.rot + self.view_rot) as i64) }
    }

    /// Geometry without the view rotation (what other viewers see).
    pub fn geom_noview(&self, page: usize) -> PageGeom {
        let p = &self.pages[page];
        PageGeom { crop: p.crop, rot: p.rot }
    }

    pub fn check_page(&self, page: usize) -> Result<()> {
        if page >= self.pages.len() {
            bail!("페이지 번호가 범위를 벗어남: {}", page + 1);
        }
        Ok(())
    }

    pub fn info(&self) -> DocInfo {
        let pages = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, _p)| {
                let g = self.geom(i);
                let (w, h) = g.display_size();
                PageMeta { w, h, rot: g.rot, label: self.pages[i].label.clone(), rev: self.page_rev.get(i).copied().unwrap_or(0) }
            })
            .collect();
        DocInfo {
            id: self.id,
            name: self.name.clone(),
            path: self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            pages,
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
            undo_label: self.undo.last().map(|s| s.label.clone()),
            redo_label: self.redo.last().map(|s| s.label.clone()),
            dirty: self.dirty,
            view_rot: self.view_rot,
            version: self.lo.version.clone(),
            was_encrypted: self.was_encrypted,
            file_size: self.cur.len() as u64,
            secured: self.security.is_some(),
        }
    }

    /// Run an edit on the lopdf model. On failure the document is restored.
    pub fn edit<T>(&mut self, label: &str, changed: Changed, f: impl FnOnce(&mut Document, &[PageInfo]) -> Result<T>) -> Result<T> {
        let before = self.cur.clone();
        let pages = self.pages.clone();
        let out = match f(&mut self.lo, &pages) {
            Ok(v) => v,
            Err(e) => {
                self.restore_lo(&before)?;
                return Err(e);
            }
        };
        if let Err(e) = self.refresh(changed) {
            self.restore_lo(&before)?;
            self.cur = before;
            self.reload_pdfium()?;
            self.recompute_pages()?;
            return Err(e);
        }
        self.push_undo(Snap { bytes: before, label: label.to_string() });
        self.redo.clear();
        self.dirty = true;
        Ok(out)
    }

    fn restore_lo(&mut self, bytes: &[u8]) -> Result<()> {
        let mut lo = Document::load_mem(bytes).map_err(|e| anyhow!("문서 복원 실패: {e}"))?;
        normalize(&mut lo)?;
        self.lo = lo;
        Ok(())
    }

    fn push_undo(&mut self, s: Snap) {
        self.undo.push(s);
        while self.undo.len() > UNDO_LIMIT || (self.undo.len() > 1 && self.undo.iter().map(|s| s.bytes.len()).sum::<usize>() > UNDO_BYTES_LIMIT) {
            self.undo.remove(0);
        }
    }

    fn refresh(&mut self, changed: Changed) -> Result<()> {
        self.cur = serialize(&mut self.lo)?;
        self.reload_pdfium()?;
        let old_len = self.pages.len();
        self.recompute_pages()?;
        self.rev += 1;
        let rev = self.rev;
        match changed {
            Changed::Pages(list) if self.pages.len() == old_len => {
                for p in list {
                    if p < self.page_rev.len() {
                        self.page_rev[p] = rev;
                    }
                    self.text_cache.remove(&p);
                }
            }
            Changed::None if self.pages.len() == old_len => {}
            _ => {
                self.page_rev = vec![rev; self.pages.len()];
                self.text_cache.clear();
            }
        }
        Ok(())
    }

    pub fn undo(&mut self) -> Result<()> {
        let s = self.undo.pop().ok_or_else(|| anyhow!("되돌릴 작업이 없음"))?;
        let cur = std::mem::take(&mut self.cur);
        self.redo.push(Snap { bytes: cur, label: s.label.clone() });
        self.load_state(s.bytes)
    }

    pub fn redo(&mut self) -> Result<()> {
        let s = self.redo.pop().ok_or_else(|| anyhow!("다시 실행할 작업이 없음"))?;
        let cur = std::mem::take(&mut self.cur);
        self.undo.push(Snap { bytes: cur, label: s.label.clone() });
        self.load_state(s.bytes)
    }

    fn load_state(&mut self, bytes: Vec<u8>) -> Result<()> {
        self.restore_lo(&bytes)?;
        self.cur = bytes;
        self.reload_pdfium()?;
        self.recompute_pages()?;
        self.rev += 1;
        self.page_rev = vec![self.rev; self.pages.len()];
        self.text_cache.clear();
        self.dirty = true;
        Ok(())
    }

    pub fn set_view_rotation(&mut self, rot: i32) {
        self.view_rot = norm_rot(rot as i64);
        self.rev += 1;
        self.page_rev = vec![self.rev; self.pages.len()];
    }

    /// Write the document to `path`. `version` like "1.7" (optional).
    pub fn save(&mut self, path: &Path, version: Option<&str>) -> Result<()> {
        let mut lo = self.lo.clone();
        if let Some(v) = version {
            lo.version = v.to_string();
        }
        set_producer(&mut lo);
        lo.prune_objects();
        lo.compress();
        let bytes = match &self.security {
            Some(sec) => crate::security::encrypted_bytes(&lo, sec)?,
            None => {
                let modern = lo.version.as_str() >= "1.5" || version.is_none();
                crate::compress::save_compact(&mut lo, modern)?
            }
        };
        write_atomic(path, &bytes)?;
        self.path = Some(path.to_path_buf());
        self.name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.dirty = false;
        Ok(())
    }

    /// Serialize the current state to bytes (used by export features).
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut lo = self.lo.clone();
        set_producer(&mut lo);
        lo.prune_objects();
        lo.compress();
        serialize(&mut lo)
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{}.tmp-{}", path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), random_tag()));
    std::fs::write(&tmp, bytes).map_err(|e| anyhow!("파일을 쓸 수 없음 ({}): {e}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        // The target may be locked by another program; try writing directly.
        std::fs::write(path, bytes).map_err(|e2| anyhow!("파일을 저장할 수 없음: {e2} ({e}). 다른 프로그램에서 파일을 열고 있는지 확인하세요."))?;
    }
    Ok(())
}

pub fn set_producer(lo: &mut Document) {
    let info_id = match lo.trailer.get(b"Info").ok().and_then(|o| o.as_reference().ok()) {
        Some(id) if lo.objects.contains_key(&id) => id,
        _ => {
            let id = lo.add_object(Dictionary::new());
            lo.trailer.set("Info", id);
            id
        }
    };
    if let Ok(Object::Dictionary(d)) = lo.get_object_mut(info_id) {
        d.set("Producer", text_obj("PDF editor"));
        d.set("ModDate", text_obj(&pdf_date_now()));
    }
}

pub fn serialize(lo: &mut Document) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    lo.save_to(&mut out).map_err(|e| anyhow!("PDF 직렬화 실패: {e}"))?;
    Ok(out)
}

/// Flatten the page tree into a single /Pages node, materialize inherited
/// attributes and make every annotation an indirect object.
pub fn normalize(lo: &mut Document) -> Result<()> {
    let page_ids: Vec<ObjectId> = lo.page_iter().collect();
    if page_ids.is_empty() {
        bail!("페이지가 없는 PDF입니다");
    }
    let root_id = match lo.catalog()?.get(b"Pages") {
        Ok(Object::Reference(id)) => *id,
        _ => {
            let id = lo.add_object(Dictionary::new());
            lo.catalog_mut()?.set("Pages", id);
            id
        }
    };
    let inheritable: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
    for &pid in &page_ids {
        let mut found: Vec<(Vec<u8>, Object)> = Vec::new();
        {
            let page = get_dict(lo, pid)?;
            for key in inheritable {
                if page.has(key) {
                    continue;
                }
                let mut parent = page.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
                let mut depth = 0;
                while let Some(par) = parent {
                    depth += 1;
                    if depth > 64 {
                        break;
                    }
                    let Ok(pd) = get_dict(lo, par) else { break };
                    if let Ok(v) = pd.get(key) {
                        found.push((key.to_vec(), v.clone()));
                        break;
                    }
                    parent = pd.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
                }
            }
        }
        // Resolve /Annots: make it a direct array of references.
        let annots: Option<Vec<Object>> = {
            let page = get_dict(lo, pid)?;
            match page.get(b"Annots") {
                Ok(o) => match deref(lo, o) {
                    Object::Array(a) => Some(a.clone()),
                    _ => Some(Vec::new()),
                },
                Err(_) => None,
            }
        };
        let annots = annots.map(|list| {
            list.into_iter()
                .filter_map(|o| match o {
                    Object::Dictionary(d) => Some(Object::Reference(lo.add_object(d))),
                    Object::Reference(id) if lo.objects.contains_key(&id) => Some(Object::Reference(id)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        let page = get_dict_mut(lo, pid)?;
        for (k, v) in found {
            page.set(k, v);
        }
        if !page.has(b"MediaBox") {
            page.set("MediaBox", rect_obj([0.0, 0.0, 612.0, 792.0]));
        }
        if !page.has(b"Resources") {
            page.set("Resources", Dictionary::new());
        }
        page.set("Type", name("Page"));
        page.set("Parent", root_id);
        if let Some(a) = annots {
            page.set("Annots", Object::Array(a));
        }
    }
    let kids: Vec<Object> = page_ids.iter().map(|id| Object::Reference(*id)).collect();
    let count = kids.len() as i64;
    let root = get_dict_mut(lo, root_id)?;
    root.set("Type", name("Pages"));
    root.set("Kids", Object::Array(kids));
    root.set("Count", count);
    root.remove(b"Parent");
    Ok(())
}

pub fn page_ids(lo: &Document) -> Result<Vec<ObjectId>> {
    let root_id = lo.catalog()?.get(b"Pages")?.as_reference()?;
    let kids = get_dict(lo, root_id)?.get(b"Kids")?.as_array()?;
    Ok(kids.iter().filter_map(|o| o.as_reference().ok()).collect())
}

pub fn set_page_ids(lo: &mut Document, ids: &[ObjectId]) -> Result<()> {
    if ids.is_empty() {
        bail!("모든 페이지를 삭제할 수는 없음");
    }
    let root_id = lo.catalog()?.get(b"Pages")?.as_reference()?;
    for id in ids {
        get_dict_mut(lo, *id)?.set("Parent", root_id);
    }
    let root = get_dict_mut(lo, root_id)?;
    root.set("Kids", Object::Array(ids.iter().map(|i| Object::Reference(*i)).collect()));
    root.set("Count", ids.len() as i64);
    Ok(())
}

pub fn read_pages(lo: &Document) -> Result<Vec<PageInfo>> {
    let ids = page_ids(lo)?;
    let labels = compute_labels(lo, ids.len());
    let mut out = Vec::with_capacity(ids.len());
    for (i, id) in ids.iter().enumerate() {
        let d = get_dict(lo, *id)?;
        let media = get_rect(lo, d, b"MediaBox").filter(|r| r[2] - r[0] > 0.5 && r[3] - r[1] > 0.5).unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let crop = get_rect(lo, d, b"CropBox")
            .map(|c| norm_rect([c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])]))
            .filter(|r| r[2] - r[0] > 0.5 && r[3] - r[1] > 0.5)
            .unwrap_or(media);
        let rot = norm_rot(get_num(lo, d, b"Rotate").unwrap_or(0.0) as i64);
        out.push(PageInfo { id: *id, media, crop, rot, label: labels[i].clone() });
    }
    Ok(out)
}

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct LabelRange {
    /// 0-based first page of the range
    pub start: usize,
    /// "D" decimal, "R" upper roman, "r" lower roman, "A" upper letters, "a" lower letters, "" none
    pub style: String,
    pub prefix: String,
    pub first: u32,
}

pub fn read_label_ranges(lo: &Document) -> Vec<LabelRange> {
    let mut ranges = Vec::new();
    let Ok(cat) = lo.catalog() else { return ranges };
    let Some(tree) = dict_get(lo, cat, b"PageLabels").and_then(|o| o.as_dict().ok()) else { return ranges };
    let mut pairs: Vec<(i64, Dictionary)> = Vec::new();
    collect_nums(lo, tree, &mut pairs, 0);
    pairs.sort_by_key(|p| p.0);
    for (start, d) in pairs {
        ranges.push(LabelRange {
            start: start.max(0) as usize,
            style: get_name(lo, &d, b"S").unwrap_or_default(),
            prefix: dict_get(lo, &d, b"P").and_then(|o| obj_text(lo, o)).unwrap_or_default(),
            first: get_num(lo, &d, b"St").map(|v| v as u32).unwrap_or(1),
        });
    }
    ranges
}

fn collect_nums(lo: &Document, node: &Dictionary, out: &mut Vec<(i64, Dictionary)>, depth: u32) {
    if depth > 20 {
        return;
    }
    if let Some(Object::Array(nums)) = dict_get(lo, node, b"Nums") {
        for pair in nums.chunks(2) {
            if pair.len() == 2 {
                if let (Ok(k), Object::Dictionary(d)) = (deref(lo, &pair[0]).as_i64(), deref(lo, &pair[1])) {
                    out.push((k, d.clone()));
                }
            }
        }
    }
    if let Some(Object::Array(kids)) = dict_get(lo, node, b"Kids") {
        for k in kids {
            if let Object::Dictionary(d) = deref(lo, k) {
                collect_nums(lo, d, out, depth + 1);
            }
        }
    }
}

pub fn format_label(style: &str, prefix: &str, n: u32) -> String {
    let num = match style {
        "D" => n.to_string(),
        "R" => roman(n, true),
        "r" => roman(n, false),
        "A" => alpha(n, true),
        "a" => alpha(n, false),
        _ => String::new(),
    };
    format!("{prefix}{num}")
}

pub fn compute_labels(lo: &Document, count: usize) -> Vec<String> {
    let ranges = read_label_ranges(lo);
    (0..count)
        .map(|i| {
            match ranges.iter().filter(|r| r.start <= i).last() {
                Some(r) => {
                    let l = format_label(&r.style, &r.prefix, r.first + (i - r.start) as u32);
                    if l.is_empty() {
                        (i + 1).to_string()
                    } else {
                        l
                    }
                }
                None => (i + 1).to_string(),
            }
        })
        .collect()
}

pub fn write_label_ranges(lo: &mut Document, ranges: &[LabelRange]) -> Result<()> {
    let mut nums = Vec::new();
    let mut sorted = ranges.to_vec();
    sorted.sort_by_key(|r| r.start);
    sorted.dedup_by_key(|r| r.start);
    for r in &sorted {
        let mut d = Dictionary::new();
        d.set("Type", name("PageLabel"));
        if !r.style.is_empty() {
            d.set("S", name(&r.style));
        }
        if !r.prefix.is_empty() {
            d.set("P", text_obj(&r.prefix));
        }
        if r.first != 1 {
            d.set("St", r.first as i64);
        }
        nums.push(Object::Integer(r.start as i64));
        nums.push(Object::Dictionary(d));
    }
    let cat = lo.catalog_mut()?;
    if nums.is_empty() {
        cat.remove(b"PageLabels");
    } else {
        let mut tree = Dictionary::new();
        tree.set("Nums", Object::Array(nums));
        cat.set("PageLabels", tree);
    }
    Ok(())
}

/// Create a new empty document with `count` pages of the given size.
pub fn blank_document(w: f32, h: f32, count: usize) -> Document {
    let mut lo = Document::with_version("1.7");
    let pages_id = lo.new_object_id();
    let mut kids = Vec::new();
    for _ in 0..count.max(1) {
        let content = lo.add_object(lopdf::Stream::new(Dictionary::new(), Vec::new()));
        let mut page = Dictionary::new();
        page.set("Type", name("Page"));
        page.set("Parent", pages_id);
        page.set("MediaBox", rect_obj([0.0, 0.0, w, h]));
        page.set("Resources", Dictionary::new());
        page.set("Contents", content);
        kids.push(Object::Reference(lo.add_object(page)));
    }
    let mut pages = Dictionary::new();
    pages.set("Type", name("Pages"));
    pages.set("Count", kids.len() as i64);
    pages.set("Kids", Object::Array(kids));
    lo.objects.insert(pages_id, Object::Dictionary(pages));
    let mut cat = Dictionary::new();
    cat.set("Type", name("Catalog"));
    cat.set("Pages", pages_id);
    let cat_id = lo.add_object(cat);
    lo.trailer.set("Root", cat_id);
    lo
}
