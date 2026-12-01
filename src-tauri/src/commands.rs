use crate::engine::Engine;
use anyhow::{anyhow, bail};
use pdfcore::annots::{self, AnnotInfo, AnnotModel, AnnotPatch};
use pdfcore::compress::{self, CompressOpts, CompressResult};
use pdfcore::deco::{self, DecoInfo, DecoParams};
use pdfcore::doc::{Changed, Doc, DocInfo, LabelRange, OpenError};
use pdfcore::objects::{self, ObjInfo, ObjModel};
use pdfcore::outline::{self, LinkInfo, OutlineItem};
use pdfcore::text::{PageText, SearchHit};
use pdfcore::{pages, render, text, util, Core};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub static ENGINE: OnceLock<Engine> = OnceLock::new();

pub fn engine() -> &'static Engine {
    ENGINE.get().expect("engine")
}

type R<T> = Result<T, String>;

fn open_err(e: OpenError) -> anyhow::Error {
    match e {
        OpenError::NeedPassword => anyhow!("NEED_PASSWORD"),
        OpenError::WrongPassword => anyhow!("WRONG_PASSWORD"),
        OpenError::Other(e) => e,
    }
}

#[derive(Serialize)]
pub struct Created {
    pub info: DocInfo,
    pub id: String,
}

// ---------------------------------------------------------------- documents

#[tauri::command]
pub async fn open_document(path: String, password: Option<String>) -> R<DocInfo> {
    engine()
        .run(move |c| {
            // already open? return the existing document
            if let Some(d) = c.docs.values().find(|d| d.path.as_deref() == Some(Path::new(&path))) {
                return Ok(d.info());
            }
            let d = c.open(Path::new(&path), password.as_deref()).map_err(open_err)?;
            Ok(d.info())
        })
        .await
}

#[tauri::command]
pub async fn new_document(width: f32, height: f32, count: usize) -> R<DocInfo> {
    engine()
        .run(move |c| {
            let lo = pdfcore::doc::blank_document(width, height, count);
            let id = c.alloc_id();
            let mut d = Doc::from_lopdf(c.pdfium, id, lo, "새 문서.pdf".into(), None)?;
            d.dirty = true;
            Ok(c.insert(d).info())
        })
        .await
}

#[tauri::command]
pub async fn create_from_images(paths: Vec<String>) -> R<DocInfo> {
    engine()
        .run(move |c| {
            let p: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            let lo = pages::images_to_document(&p)?;
            let id = c.alloc_id();
            let name = p.first().and_then(|x| x.file_stem()).map(|s| format!("{}.pdf", s.to_string_lossy())).unwrap_or_else(|| "이미지.pdf".into());
            let d = Doc::from_lopdf(c.pdfium, id, lo, name, None)?;
            Ok(c.insert(d).info())
        })
        .await
}

#[tauri::command]
pub async fn close_document(id: u32) -> R<()> {
    engine().run(move |c| Ok(c.close(id))).await
}

#[tauri::command]
pub async fn doc_info(id: u32) -> R<DocInfo> {
    engine().run(move |c| Ok(c.doc(id)?.info())).await
}

#[tauri::command]
pub async fn save_document(id: u32, path: Option<String>, version: Option<String>) -> R<DocInfo> {
    engine()
        .run(move |c| {
            let d = c.doc(id)?;
            let p = match path.map(PathBuf::from).or_else(|| d.path.clone()) {
                Some(p) => p,
                None => bail!("저장할 위치를 선택하세요"),
            };
            d.save(&p, version.as_deref())?;
            Ok(d.info())
        })
        .await
}

#[tauri::command]
pub async fn undo(id: u32) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.undo()?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn redo(id: u32) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.redo()?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn set_view_rotation(id: u32, rot: i32) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.set_view_rotation(rot);
        Ok(d.info())
    }).await
}

#[derive(Serialize)]
pub struct DocProps {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    pub created: String,
    pub modified: String,
    pub version: String,
    pub pages: usize,
    pub size: u64,
    pub path: Option<String>,
    pub page_size: [f32; 2],
}

#[tauri::command]
pub async fn doc_properties(id: u32) -> R<DocProps> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let lo = &d.lo;
        let info = lo.trailer.get(b"Info").ok().map(|o| util::deref(lo, o)).and_then(|o| o.as_dict().ok()).cloned().unwrap_or_default();
        let g = |k: &[u8]| util::dict_get(lo, &info, k).and_then(|o| util::obj_text(lo, o)).unwrap_or_default();
        let size = d.path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(d.current_bytes().len() as u64);
        let p0 = d.geom_noview(0).display_size();
        Ok(DocProps {
            title: g(b"Title"),
            author: g(b"Author"),
            subject: g(b"Subject"),
            keywords: g(b"Keywords"),
            creator: g(b"Creator"),
            producer: g(b"Producer"),
            created: g(b"CreationDate"),
            modified: g(b"ModDate"),
            version: lo.version.clone(),
            pages: d.page_count(),
            size,
            path: d.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            page_size: [p0.0, p0.1],
        })
    }).await
}

// ---------------------------------------------------------------- text

#[tauri::command]
pub async fn page_text(id: u32, page: usize) -> R<PageText> {
    engine().run(move |c| Ok((*text::page_text(c.doc(id)?, page)?).clone())).await
}

#[tauri::command]
pub async fn search_text(id: u32, query: String, case_sensitive: bool, whole_word: bool, from: usize, to: usize) -> R<Vec<SearchHit>> {
    engine().run(move |c| text::search(c.doc(id)?, &query, case_sensitive, whole_word, from, to)).await
}

#[tauri::command]
pub async fn text_in_rects(id: u32, page: usize, rects: Vec<[f32; 4]>) -> R<String> {
    engine().run(move |c| Ok(text::page_text(c.doc(id)?, page)?.text_in_rects(&rects))).await
}

#[tauri::command]
pub async fn pages_text(id: u32, pages: Vec<usize>, markers: bool) -> R<String> {
    engine().run(move |c| text::pages_text(c.doc(id)?, &pages, markers)).await
}

// ---------------------------------------------------------------- annotations

fn page_ctx(d: &Doc, page: usize) -> anyhow::Result<(pdfcore::doc::PageInfo, pdfcore::geom::PageGeom, pdfcore::geom::PageGeom)> {
    d.check_page(page)?;
    Ok((d.pages[page].clone(), d.geom(page), d.geom_noview(page)))
}

#[tauri::command]
pub async fn page_annots(id: u32, page: usize) -> R<Vec<AnnotInfo>> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.check_page(page)?;
        Ok(annots::list(&d.lo, d.pages[page].id, &d.geom(page)))
    }).await
}

#[tauri::command]
pub async fn create_annot(id: u32, page: usize, model: AnnotModel) -> R<Created> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (pi, gv, gn) = page_ctx(d, page)?;
        let dest = model.dest_page.and_then(|p| d.pages.get(p).map(|x| x.id));
        let label = annot_label(&model.kind);
        let aid = d.edit(&label, Changed::Pages(vec![page]), |lo, _| {
            let aid = annots::create(lo, &pi, &gv, &gn, &model)?;
            if let (Some(dp), true) = (dest, model.uri.as_deref().map(|u| u.trim().is_empty()).unwrap_or(true)) {
                annots::set_link_dest(lo, aid, dp)?;
            }
            Ok(aid)
        })?;
        Ok(Created { info: d.info(), id: annots::id_str(aid) })
    }).await
}

fn annot_label(kind: &str) -> String {
    match kind {
        "highlight" => "강조",
        "area" => "영역 강조",
        "underline" => "밑줄",
        "strikeout" => "취소선",
        "squiggly" => "구불구불한 선",
        "caret" => "삽입 기호",
        "ink" => "연필",
        "freetext" => "텍스트 주석",
        "square" | "circle" | "line" | "polygon" | "polyline" => "도형",
        "note" => "노트",
        "stamp" => "스탬프",
        "file" => "첨부 파일",
        "link" => "링크",
        "distance" | "perimeter" | "area_measure" => "측정",
        _ => "주석",
    }
    .to_string()
}

#[tauri::command]
pub async fn update_annot(id: u32, page: usize, annot_id: String, patch: AnnotPatch) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (_pi, gv, gn) = page_ctx(d, page)?;
        let aid = annots::parse_id(&annot_id)?;
        d.edit("주석 수정", Changed::Pages(vec![page]), |lo, _| annots::update(lo, aid, &gv, &gn, &patch))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn delete_annots(id: u32, page: usize, ids: Vec<String>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (pi, _, _) = page_ctx(d, page)?;
        let parsed: Vec<_> = ids.iter().filter_map(|s| annots::parse_id(s).ok()).collect();
        d.edit("주석 삭제", Changed::Pages(vec![page]), |lo, _| annots::delete(lo, pi.id, &parsed))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn erase_ink(id: u32, page: usize, points: Vec<[f32; 2]>, radius: f32) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (pi, gv, gn) = page_ctx(d, page)?;
        let changed = annots::list(&d.lo, pi.id, &gv).iter().any(|a| a.subtype == "Ink");
        if changed {
            d.edit("지우개", Changed::Pages(vec![page]), |lo, _| annots::erase_ink(lo, pi.id, &gv, &gn, &points, radius).map(|_| ()))?;
        }
        Ok(d.info())
    }).await
}

#[derive(Serialize)]
pub struct MemoResult {
    pub info: DocInfo,
    pub count: usize,
}

#[tauri::command]
pub async fn generate_memos(id: u32, range: String, kinds: Vec<String>, author: String) -> R<MemoResult> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let idx = util::parse_ranges(&range, d.page_count())?;
        let mut jobs: Vec<(pdfcore::lopdf_reexport::ObjectId, String)> = Vec::new();
        for p in idx {
            let list = annots::list(&d.lo, d.pages[p].id, &d.geom(p));
            let t = text::page_text(d, p)?;
            for a in list {
                if !kinds.contains(&a.model.kind) || !a.model.contents.is_empty() {
                    continue;
                }
                let txt = if !a.model.rects.is_empty() { t.text_in_rects(&a.model.rects) } else { String::new() };
                let txt = if txt.is_empty() { annot_label(&a.model.kind) } else { txt };
                if let Ok(aid) = annots::parse_id(&a.id) {
                    jobs.push((aid, txt));
                }
            }
        }
        let count = jobs.len();
        if count > 0 {
            d.edit("메모 생성", Changed::None, |lo, _| {
                for (aid, txt) in &jobs {
                    annots::set_memo(lo, *aid, txt, &author)?;
                }
                Ok(())
            })?;
        }
        Ok(MemoResult { info: d.info(), count })
    }).await
}

// ---------------------------------------------------------------- edit objects

#[tauri::command]
pub async fn page_objects(id: u32, page: usize) -> R<Vec<ObjInfo>> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.check_page(page)?;
        Ok(objects::list(&d.lo, d.pages[page].id, &d.geom(page)))
    }).await
}

#[tauri::command]
pub async fn add_object(id: u32, page: usize, model: ObjModel) -> R<Created> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (pi, gv, gn) = page_ctx(d, page)?;
        let mut m = model;
        if m.kind == "text" {
            m.rect = objects::fit_text_rect(&m)?;
        }
        let label = if m.kind == "image" { "이미지 추가" } else { "텍스트 추가" };
        let oid = d.edit(label, Changed::Pages(vec![page]), |lo, _| objects::add(lo, &pi, &gv, &gn, &m))?;
        Ok(Created { info: d.info(), id: oid })
    }).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn update_object(id: u32, page: usize, obj_id: String, rect: Option<[f32; 4]>, dx: f32, dy: f32, model: Option<ObjModel>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (pi, gv, gn) = page_ctx(d, page)?;
        d.edit("개체 수정", Changed::Pages(vec![page]), |lo, _| objects::update(lo, &pi, &gv, &gn, &obj_id, rect, dx, dy, model.as_ref()))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn delete_object(id: u32, page: usize, obj_id: String) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let (pi, _, _) = page_ctx(d, page)?;
        d.edit("개체 삭제", Changed::Pages(vec![page]), |lo, _| objects::delete(lo, pi.id, &obj_id))?;
        Ok(d.info())
    }).await
}

// ---------------------------------------------------------------- links & outline

#[tauri::command]
pub async fn page_links(id: u32, page: usize) -> R<Vec<LinkInfo>> {
    engine().run(move |c| outline::page_links(c.doc(id)?, page)).await
}

#[tauri::command]
pub async fn get_outline(id: u32) -> R<Vec<OutlineItem>> {
    engine().run(move |c| Ok(outline::read_outline(c.doc(id)?))).await
}

#[tauri::command]
pub async fn set_outline(id: u32, items: Vec<OutlineItem>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("북마크 수정", Changed::None, |lo, pages| outline::write_outline(lo, pages, &items))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn auto_outline(id: u32) -> R<Vec<OutlineItem>> {
    engine().run(move |c| outline::auto_outline(c.doc(id)?)).await
}

// ---------------------------------------------------------------- pages

#[tauri::command]
pub async fn rotate_pages(id: u32, pages: Vec<usize>, delta: i32) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("페이지 회전", Changed::All, |lo, p| pages::rotate_pages(lo, p, &pages, delta))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn delete_pages(id: u32, pages: Vec<usize>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("페이지 삭제", Changed::All, |lo, _| pages::delete_pages(lo, &pages))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn move_pages(id: u32, pages: Vec<usize>, to: usize) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("페이지 이동", Changed::All, |lo, _| pages::move_pages(lo, &pages, to))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn insert_blank(id: u32, at: usize, width: f32, height: f32, count: usize) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("빈 페이지 삽입", Changed::All, |lo, _| pages::insert_blank(lo, at, width, height, count))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn insert_pdf(id: u32, path: String, ranges: String, at: usize) -> R<DocInfo> {
    engine().run(move |c| {
        let src = load_any(&path)?;
        let n = pdfcore::doc::page_ids(&src)?.len();
        let idx = util::parse_ranges(&ranges, n)?;
        let d = c.doc(id)?;
        d.edit("PDF 삽입", Changed::All, |lo, _| pages::insert_from(lo, &src, &idx, at).map(|_| ()))?;
        Ok(d.info())
    }).await
}

fn load_any(path: &str) -> anyhow::Result<pdfcore::lopdf_reexport::Document> {
    let p = Path::new(path);
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "pdf" {
        pages::load_external(p, None)
    } else {
        pages::images_to_document(&[p.to_path_buf()])
    }
}

#[tauri::command]
pub async fn replace_pages(id: u32, pages: Vec<usize>, path: String, src_ranges: String) -> R<DocInfo> {
    engine().run(move |c| {
        let src = load_any(&path)?;
        let n = pdfcore::doc::page_ids(&src)?.len();
        let idx = util::parse_ranges(&src_ranges, n)?;
        let d = c.doc(id)?;
        d.edit("페이지 바꾸기", Changed::All, |lo, _| pages::replace_pages(lo, &pages, &src, &idx))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn extract_pages(id: u32, pages: Vec<usize>, delete_after: bool) -> R<DocInfo> {
    engine().run(move |c| {
        let (lo, name) = {
            let d = c.doc(id)?;
            let lo = pages::extract(&d.lo, &pages)?;
            let stem = Path::new(&d.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            (lo, format!("{stem}_추출.pdf"))
        };
        if delete_after {
            let d = c.doc(id)?;
            d.edit("추출 후 삭제", Changed::All, |l, _| pages::delete_pages(l, &pages))?;
        }
        let nid = c.alloc_id();
        let nd = Doc::from_lopdf(c.pdfium, nid, lo, name, None)?;
        Ok(c.insert(nd).info())
    }).await
}

#[derive(Deserialize)]
pub struct SplitReq {
    /// every | size | bookmarks | ranges
    pub mode: String,
    pub value: String,
    pub out_dir: String,
    pub base_name: String,
}

#[tauri::command]
pub async fn split_document(id: u32, req: SplitReq) -> R<Vec<String>> {
    engine().run(move |c| {
        let groups: Vec<Vec<usize>> = {
            let d = c.doc(id)?;
            let n = d.page_count();
            match req.mode.as_str() {
                "every" => pages::split_groups_every(n, req.value.trim().parse().map_err(|_| anyhow!("페이지 수를 입력하세요"))?),
                "size" => {
                    let mb: f32 = req.value.trim().parse().map_err(|_| anyhow!("파일 크기(MB)를 입력하세요"))?;
                    pages::split_groups_by_size(&d.lo, (mb * 1024.0 * 1024.0) as usize)?
                }
                "bookmarks" => {
                    let ol = outline::read_outline(d);
                    let mut starts: Vec<usize> = ol.iter().filter_map(|o| o.page).collect();
                    starts.sort_unstable();
                    starts.dedup();
                    if starts.is_empty() {
                        bail!("최상위 북마크가 없음");
                    }
                    if starts[0] != 0 {
                        starts.insert(0, 0);
                    }
                    let mut g = Vec::new();
                    for (i, s) in starts.iter().enumerate() {
                        let e = starts.get(i + 1).copied().unwrap_or(n);
                        g.push((*s..e).collect());
                    }
                    g
                }
                _ => req.value.split(';').filter(|s| !s.trim().is_empty()).map(|s| util::parse_ranges(s, n)).collect::<anyhow::Result<Vec<_>>>()?,
            }
        };
        let d = c.doc(id)?;
        let mut out = Vec::new();
        let width = groups.len().to_string().len().max(2);
        for (k, g) in groups.iter().enumerate() {
            if g.is_empty() {
                continue;
            }
            let mut sub = pages::extract(&d.lo, g)?;
            let path = Path::new(&req.out_dir).join(format!("{}_{:0width$}.pdf", req.base_name, k + 1, width = width));
            pages::save_document(&mut sub, &path)?;
            out.push(path.to_string_lossy().into_owned());
        }
        Ok(out)
    }).await
}

#[tauri::command]
pub async fn split_page_regions(id: u32, pages: Vec<usize>, vertical: Vec<f32>, horizontal: Vec<f32>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let view_rot = d.view_rot;
        d.edit("페이지 분할", Changed::All, |lo, p| {
            let f = |pi: &pdfcore::doc::PageInfo| -> Vec<[f32; 4]> {
                let g = pdfcore::geom::PageGeom { crop: pi.crop, rot: pdfcore::geom::norm_rot((pi.rot + view_rot) as i64) };
                let (w, h) = g.display_size();
                let mut xs = vec![0.0];
                xs.extend(vertical.iter().map(|v| v.clamp(0.0, 1.0) * w));
                xs.push(w);
                let mut ys = vec![0.0];
                ys.extend(horizontal.iter().map(|v| v.clamp(0.0, 1.0) * h));
                ys.push(h);
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let mut out = Vec::new();
                for yw in ys.windows(2) {
                    for xw in xs.windows(2) {
                        if xw[1] - xw[0] > 2.0 && yw[1] - yw[0] > 2.0 {
                            out.push(g.rect_to_user([xw[0], yw[0], xw[1], yw[1]]));
                        }
                    }
                }
                out
            };
            pages::split_page_regions(lo, p, &pages, &f)
        })?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn crop_pages(id: u32, pages: Vec<usize>, margins: Option<[f32; 4]>, rect: Option<[f32; 4]>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let rects: Vec<[f32; 4]> = pages
            .iter()
            .map(|&p| {
                let g = d.geom(p);
                match (margins, rect) {
                    (_, Some(r)) => g.rect_to_user(r),
                    (Some(m), None) => pages::margins_to_user(&g, m),
                    _ => d.pages[p].crop,
                }
            })
            .collect();
        d.edit("자르기", Changed::All, |lo, p| pages::crop_pages(lo, p, &pages, &rects))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn resize_pages(id: u32, pages: Vec<usize>, width: f32, height: f32, mode: String) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("페이지 크기", Changed::All, |lo, p| pages::resize_pages(lo, p, &pages, width, height, &mode))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn get_page_labels(id: u32) -> R<Vec<LabelRange>> {
    engine().run(move |c| Ok(pdfcore::doc::read_label_ranges(&c.doc(id)?.lo))).await
}

#[tauri::command]
pub async fn set_page_labels(id: u32, ranges: Vec<LabelRange>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.edit("페이지 레이블", Changed::All, |lo, _| pdfcore::doc::write_label_ranges(lo, &ranges))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn get_page_boxes(id: u32, page: usize) -> R<HashMap<String, [f32; 4]>> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        d.check_page(page)?;
        Ok(pages::get_boxes(&d.lo, &d.pages[page]))
    }).await
}

/// margins: left, top, right, bottom relative to the media box, in display orientation (no view rotation)
#[tauri::command]
pub async fn set_page_box(id: u32, pages: Vec<usize>, which: String, margins: [f32; 4]) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let rects: Vec<[f32; 4]> = pages
            .iter()
            .map(|&p| {
                let pi = &d.pages[p];
                let g = pdfcore::geom::PageGeom { crop: pi.media, rot: pi.rot };
                pages::margins_to_user(&g, margins)
            })
            .collect();
        d.edit("페이지 박스", Changed::All, |lo, p| pages::set_box(lo, p, &pages, &which, &rects))?;
        Ok(d.info())
    }).await
}

#[derive(Deserialize)]
pub struct MergeItem {
    pub path: String,
    pub ranges: String,
}

#[tauri::command]
pub async fn merge_files(items: Vec<MergeItem>, bookmarks: bool, out_path: Option<String>) -> R<DocInfo> {
    engine().run(move |c| {
        let mut list = Vec::new();
        for it in &items {
            let p = PathBuf::from(&it.path);
            let idx = if it.ranges.trim().is_empty() {
                vec![]
            } else {
                let src = load_any(&it.path)?;
                let n = pdfcore::doc::page_ids(&src)?.len();
                util::parse_ranges(&it.ranges, n)?
            };
            list.push((p, idx));
        }
        let mut lo = pages::merge(&list, bookmarks)?;
        let id = c.alloc_id();
        if let Some(op) = &out_path {
            pages::save_document(&mut lo, Path::new(op))?;
            let d = c.open(Path::new(op), None).map_err(open_err)?;
            return Ok(d.info());
        }
        let d = Doc::from_lopdf(c.pdfium, id, lo, "병합된 문서.pdf".into(), None)?;
        Ok(c.insert(d).info())
    }).await
}

#[tauri::command]
pub async fn compress_files(paths: Vec<String>, opts: CompressOpts, out_dir: Option<String>, suffix: String) -> R<Vec<CompressResult>> {
    engine().run(move |_c| {
        let mut out = Vec::new();
        for p in &paths {
            let input = Path::new(p);
            let dir = out_dir.as_ref().map(PathBuf::from).unwrap_or_else(|| input.parent().map(|x| x.to_path_buf()).unwrap_or_default());
            let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "문서".into());
            let target = dir.join(format!("{stem}{suffix}.pdf"));
            out.push(compress::compress_file(input, &target, &opts)?);
        }
        Ok(out)
    }).await
}

/// Compress the open document (current state, including unsaved edits) into `out_path`.
#[tauri::command]
pub async fn compress_open_document(id: u32, opts: CompressOpts, out_path: String) -> R<CompressResult> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let before = d.path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(d.current_bytes().len() as u64);
        let bytes = d.to_bytes()?;
        let mut lo = pdfcore::lopdf_reexport::Document::load_mem(&bytes).map_err(|e| anyhow!("{e}"))?;
        let images = compress::compress_document(&mut lo, &opts)?;
        let out = compress::save_compact(&mut lo, opts.object_streams)?;
        pdfcore::doc::write_atomic(Path::new(&out_path), &out)?;
        Ok(CompressResult { before, after: out.len() as u64, images, path: out_path.clone() })
    }).await
}

// ---------------------------------------------------------------- decorations

#[tauri::command]
pub async fn add_decoration(id: u32, params: DecoParams) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let mut p = params;
        if p.file_name.is_empty() {
            p.file_name = d.name.clone();
        }
        let label = deco_label(&p.kind);
        d.edit(&label, Changed::All, |lo, pages| deco::apply(lo, pages, &p).map(|_| ()))?;
        Ok(d.info())
    }).await
}

fn deco_label(kind: &str) -> String {
    match kind {
        "watermark" => "워터마크",
        "background" => "배경화면",
        "header" => "머리글 & 바닥글",
        "pagenum" => "페이지 번호",
        "bates" => "베이츠 번호",
        _ => "꾸미기",
    }
    .into()
}

#[tauri::command]
pub async fn list_decorations(id: u32) -> R<Vec<DecoInfo>> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        Ok(deco::list(&d.lo, &d.pages))
    }).await
}

#[tauri::command]
pub async fn remove_decorations(id: u32, ids: Vec<String>, kind: Option<String>) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let label = format!("{} 제거", deco_label(kind.as_deref().unwrap_or("")));
        d.edit(&label, Changed::All, |lo, pages| deco::remove(lo, pages, &ids, kind.as_deref()).map(|_| ()))?;
        Ok(d.info())
    }).await
}

#[tauri::command]
pub async fn update_decoration(id: u32, deco_id: String, params: DecoParams) -> R<DocInfo> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let label = format!("{} 편집", deco_label(&params.kind));
        d.edit(&label, Changed::All, |lo, pages| {
            deco::remove(lo, pages, &[deco_id.clone()], None)?;
            deco::apply(lo, pages, &params).map(|_| ())
        })?;
        Ok(d.info())
    }).await
}

// ---------------------------------------------------------------- fonts, images, attachments

#[tauri::command]
pub async fn list_fonts() -> R<Vec<pdfcore::fonts::FontFamilyInfo>> {
    tauri::async_runtime::spawn_blocking(pdfcore::fonts::list_families).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn copy_region(id: u32, page: usize, rect: [f32; 4], dpi: f32) -> R<()> {
    let img = engine().run(move |c| render::render_region(c.doc(id)?, page, rect, dpi, true)).await?;
    tauri::async_runtime::spawn_blocking(move || -> R<()> {
        let mut cb = arboard::Clipboard::new().map_err(|e| format!("클립보드를 열 수 없음: {e}"))?;
        cb.set_image(arboard::ImageData { width: img.width as usize, height: img.height as usize, bytes: std::borrow::Cow::Owned(img.data) })
            .map_err(|e| format!("클립보드 복사 실패: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_region(id: u32, page: usize, rect: [f32; 4], dpi: f32, path: String) -> R<()> {
    engine().run(move |c| {
        let img = render::render_region(c.doc(id)?, page, rect, dpi, true)?;
        save_image(&img, Path::new(&path), 92)
    }).await
}

fn save_image(img: &render::Rgba, path: &Path, quality: u8) -> anyhow::Result<()> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "jpg" || ext == "jpeg" {
        let rgb = render::to_rgb_image(img);
        let mut f = std::fs::File::create(path)?;
        let mut enc = pdfcore::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, quality);
        enc.encode_image(&rgb)?;
    } else {
        std::fs::write(path, render::encode_png(img, false)?)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn export_images(id: u32, pages: Vec<usize>, format: String, dpi: f32, out_dir: String) -> R<Vec<String>> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        let stem = Path::new(&d.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "page".into());
        let ext = if format == "jpg" { "jpg" } else { "png" };
        let mut out = Vec::new();
        for p in pages {
            let img = render::render_rgba(d, p, dpi / 72.0, true)?;
            let path = Path::new(&out_dir).join(format!("{stem}_{:03}.{ext}", p + 1));
            save_image(&img, &path, 92)?;
            out.push(path.to_string_lossy().into_owned());
        }
        Ok(out)
    }).await
}

#[tauri::command]
pub async fn export_text(id: u32, pages: Vec<usize>, path: String) -> R<()> {
    engine().run(move |c| {
        let t = text::pages_text(c.doc(id)?, &pages, true)?;
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(t.replace('\n', "\r\n").as_bytes());
        std::fs::write(&path, bytes)?;
        Ok(())
    }).await
}

#[tauri::command]
pub async fn list_attachments(id: u32) -> R<Vec<annots::AttachmentInfo>> {
    engine().run(move |c| {
        let d = c.doc(id)?;
        Ok(annots::list_attachments(&d.lo, &d.pages))
    }).await
}

fn attachment_bytes(c: &mut Core, id: u32, source: &str, name: &str) -> anyhow::Result<(String, Vec<u8>)> {
    let d = c.doc(id)?;
    if let Some(aid) = source.strip_prefix("annot:") {
        annots::attachment_data(&d.lo, annots::parse_id(aid)?)
    } else {
        annots::doc_attachment_data(&d.lo, name)
    }
}

#[tauri::command]
pub async fn save_attachment(id: u32, source: String, name: String, path: String) -> R<()> {
    engine().run(move |c| {
        let (_, data) = attachment_bytes(c, id, &source, &name)?;
        std::fs::write(&path, data)?;
        Ok(())
    }).await
}

/// Write the attachment to a temp folder and return its path (the UI opens it).
#[tauri::command]
pub async fn extract_attachment_temp(id: u32, source: String, name: String) -> R<String> {
    engine().run(move |c| {
        let (fname, data) = attachment_bytes(c, id, &source, &name)?;
        let safe: String = fname.chars().map(|ch| if r#"\/:*?"<>|"#.contains(ch) { '_' } else { ch }).collect();
        let dir = std::env::temp_dir().join("pdf-editor-attachments").join(util::random_tag());
        std::fs::create_dir_all(&dir)?;
        let p = dir.join(if safe.is_empty() { "attachment".to_string() } else { safe });
        std::fs::write(&p, data)?;
        Ok(p.to_string_lossy().into_owned())
    }).await
}

/// Print through the Windows print dialog; PDFium draws each page directly into the printer DC.
/// Returns the printer name, or an empty string when the dialog was cancelled.
#[tauri::command]
pub async fn print_native(window: tauri::Window, id: u32, opts: pdfcore::print::PrintOpts, on_progress: tauri::ipc::Channel<[usize; 2]>) -> R<String> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let job = tauri::async_runtime::spawn_blocking(move || pdfcore::print::choose_printer(hwnd))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{e:#}"))?;
        let Some(job) = job else { return Ok(String::new()) };
        let printer = job.printer.clone();
        engine()
            .run(move |c| {
                let d = c.doc(id)?;
                let name = d.name.clone();
                pdfcore::print::print_pages(d, &job, &name, &opts, |k, n| {
                    let _ = on_progress.send([k, n]);
                })
            })
            .await?;
        Ok(printer)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, id, opts, on_progress);
        Err("UNSUPPORTED".into())
    }
}

/// Render pages for printing into temp PNG files.
#[tauri::command]
pub async fn print_prepare(id: u32, pages: Vec<usize>, dpi: f32, annots: Option<bool>) -> R<Vec<String>> {
    let annots = annots.unwrap_or(true);
    engine().run(move |c| {
        let d = c.doc(id)?;
        let dir = std::env::temp_dir().join("pdf-editor-print").join(util::random_tag());
        std::fs::create_dir_all(&dir)?;
        let mut out = Vec::new();
        for p in pages {
            let img = render::render_rgba(d, p, dpi / 72.0, annots)?;
            let path = dir.join(format!("p{:04}.png", p));
            std::fs::write(&path, render::encode_png(&img, true)?)?;
            out.push(path.to_string_lossy().into_owned());
        }
        Ok(out)
    }).await
}

#[tauri::command]
pub async fn image_size(path: String) -> R<[u32; 2]> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let (w, h) = pdfcore::images::image_size(&bytes).map_err(|e| e.to_string())?;
        Ok([w, h])
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Page image for the custom protocol: pdfpage://localhost/{doc}_{page}_{scale_milli}_{rev}_{annots}
pub fn render_for_protocol(path: &str) -> Result<Vec<u8>, String> {
    let parts: Vec<&str> = path.trim_start_matches('/').split(|c| c == '_' || c == '/').collect();
    if parts.len() < 5 {
        return Err("bad path".into());
    }
    let id: u32 = parts[0].parse().map_err(|_| "bad id")?;
    let page: usize = parts[1].parse().map_err(|_| "bad page")?;
    let scale: f32 = parts[2].parse::<f32>().map_err(|_| "bad scale")? / 1000.0;
    let annots = parts[4].starts_with('1');
    engine().call(move |c| render::render_png(c.doc(id)?, page, scale, annots))
}
