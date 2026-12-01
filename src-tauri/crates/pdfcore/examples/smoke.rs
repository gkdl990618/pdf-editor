use pdfcore::*;
use std::path::Path;
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let t = Instant::now();
    let d = core.open(Path::new(&args[1]), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("open {:?} pages={} ver={}", t.elapsed(), d.page_count(), d.lo.version);
    let info = d.info();
    println!("p1 {}x{} rot {} label {}", info.pages[0].w, info.pages[0].h, info.pages[0].rot, info.pages[0].label);
    let t = Instant::now();
    let png = render::render_png(d, 9, 1.5, true)?;
    std::fs::write("/tmp/p10.png", &png)?;
    println!("render {:?} {} bytes", t.elapsed(), png.len());
    let t = Instant::now();
    let txt = text::page_text(d, 9)?;
    println!("text {:?} chars={} first='{}'", t.elapsed(), txt.len(), txt.text_range(0, 60).replace('\n', "|"));
    for i in 0..txt.len().min(400) { if !txt.is_empty_box(i) && txt.chars[i].chars().all(|c| c > '\u{AC00}') { println!("char '{}' box {:?}", txt.chars[i], txt.rect(i)); break; } }
    let t = Instant::now();
    let hits = text::search(d, "워터마크", false, false, 0, 252)?;
    println!("search {:?} hits={} first page={:?}", t.elapsed(), hits.len(), hits.first().map(|h| (h.page, h.rects.clone(), h.context.clone())));
    d.set_view_rotation(90);
    let img = render::render_rgba(d, 9, 1.0, true)?;
    println!("rot90 render {}x{}", img.width, img.height);
    std::fs::write("/tmp/p10_r90.png", render::encode_png(&img, true)?)?;
    let t = Instant::now();
    let b = doc::serialize(&mut d.lo)?;
    println!("serialize {:?} {} bytes (orig {})", t.elapsed(), b.len(), std::fs::metadata(&args[1])?.len());
    Ok(())
}
