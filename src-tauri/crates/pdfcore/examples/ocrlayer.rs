use pdfcore::*;
use pdfcore::doc::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let d = core.open(Path::new("/tmp/manual.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let page = 0;
    let words = vec![ocr::OcrWord { text: "OCRTEST".into(), rect: [100.0, 100.0, 220.0, 124.0] }, ocr::OcrWord { text: "한글인식".into(), rect: [100.0, 140.0, 200.0, 162.0] }];
    let (pi, gv, gn) = (d.pages[page].clone(), d.geom(page), d.geom_noview(page));
    let n = d.edit("OCR", Changed::Pages(vec![page]), |lo, _| ocr::add_text_layer(lo, &pi, &gv, &gn, &words))?;
    let t = text::page_text(d, page)?;
    let s: String = t.chars.concat();
    println!("added {n}; text contains OCRTEST={} 한글인식={}", s.contains("OCRTEST"), s.contains("한글인식"));
    if let Some(i) = t.chars.iter().position(|c| c == "O") { println!("box of first O: {:?}", &t.boxes[i*4..i*4+4]); }
    if let Some(i) = t.chars.iter().position(|c| c == "T") { let j = t.chars.iter().rposition(|c| c == "T").unwrap(); println!("T first {:?} last {:?}", &t.boxes[i*4..i*4+4], &t.boxes[j*4..j*4+4]); }
    std::fs::write("/tmp/ocr_layer.png", render::render_png(d, page, 1.0, true)?)?;
    Ok(())
}
