use pdfcore::*;
use pdfcore::doc::*;
use std::path::{Path, PathBuf};
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let manual = PathBuf::from("/mnt/user-data/uploads/aaa569f0-alpdf_409_manual.pdf");
    let d = core.open(&manual, None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let page = 2;
    std::fs::write("/tmp/te_before.png", render::render_png(d, page, 1.2, true)?)?;
    let t0 = std::time::Instant::now();
    let lines = textedit::page_lines(d, page)?;
    println!("lines {} in {:?}", lines.len(), t0.elapsed());
    for l in lines.iter().take(12) {
        println!("{:?} {:?} size {} fam {} bold {} col {}", l.rect.map(|v| v.round()), l.text, l.style.size, l.style.family, l.style.bold, l.style.color);
    }
    let target = lines.iter().find(|l| l.text.contains("알PDF 소개")).cloned().expect("line");
    let gv = d.geom(page);
    let gn = d.geom_noview(page);
    let pi = d.pages[page].clone();
    let pdfium = d.pdfium();
    let t1 = std::time::Instant::now();
    d.edit("텍스트 수정", Changed::Pages(vec![page]), |lo, _| textedit::replace_line(lo, pdfium, page, &pi, &gv, &gn, target.rect, "PDF editor 소개 (수정됨)", &target.style))?;
    println!("replace in {:?}", t1.elapsed());
    std::fs::write("/tmp/te_after.png", render::render_png(d, page, 1.2, true)?)?;
    let lines2 = textedit::page_lines(d, page)?;
    println!("before old-count {} after old-count {} ; lines {} -> {} ; objects {}", lines.iter().filter(|l| l.text.contains("알PDF 소개")).count(), lines2.iter().filter(|l| l.text.contains("알PDF 소개")).count(), lines.len(), lines2.len(), objects::list(&d.lo, d.pages[page].id, &d.geom(page)).len());
    d.save(Path::new("/tmp/te_saved.pdf"), None)?;
    Ok(())
}
