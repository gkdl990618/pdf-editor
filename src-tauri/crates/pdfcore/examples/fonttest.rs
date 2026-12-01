use pdfcore::*;
use pdfcore::content::*;
use pdfcore::fonts::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let mut lo = doc::blank_document(595.0, 842.0, 1);
    let fams = list_families();
    println!("families: {} e.g. {:?}", fams.len(), fams.iter().take(3).map(|f| (&f.name, &f.local)).collect::<Vec<_>>());
    let mut fs = FontSet::new();
    let mut c = Content::new();
    let mut y = 800.0;
    for (fam, bold, italic) in [("Noto Sans CJK KR", false, false), ("Noto Serif CJK KR", true, false), ("DejaVu Serif", false, true), ("Inter", true, true), ("Carlito", false, false)] {
        let st = TextStyle { family: fam.into(), size: 18.0, bold, italic, ..Default::default() };
        let f = fs.style_font(&st)?;
        let text = format!("{fam}: 한글 폰트 테스트 Hello PDF 1234 中文 ✓");
        let (lines, _w, h) = measure_block(&mut fs, f, &text, &st, Some(500.0));
        fs.draw_lines(&mut c, f, &lines, &st, 40.0, y, 500.0);
        y -= h + 20.0;
    }
    let fonts = fs.write_all(&mut lo)?;
    println!("embedded fonts: {}", fonts.len());
    let page_id = doc::page_ids(&lo)?[0];
    let mut res = Res::default();
    res.fonts = fonts;
    let form = add_form(&mut lo, [0.0, 0.0, 595.0, 842.0], &c, &res, None, None);
    add_page_xobject(&mut lo, page_id, "PEtest", form)?;
    let s = lo.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), b"q /PEtest Do Q".to_vec()));
    set_contents(&mut lo, page_id, vec![lopdf::Object::Reference(s)])?;
    let mut d = doc::Doc::from_lopdf(core.pdfium, 1, lo, "t.pdf".into(), None)?;
    std::fs::write("/tmp/font.png", render::render_png(&d, 0, 1.3, true)?)?;
    let t = text::page_text(&mut d, 0)?;
    println!("extracted: {}", t.all_text().replace('\n', " | "));
    d.save(Path::new("/tmp/font.pdf"), None)?;
    println!("size {}", std::fs::metadata("/tmp/font.pdf")?.len());
    Ok(())
}
