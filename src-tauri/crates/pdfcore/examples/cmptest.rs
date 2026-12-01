use pdfcore::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let a = core.open(Path::new("/tmp/manual.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?.id;
    let b = core.open(Path::new("/tmp/te_saved.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?.id;
    let t = std::time::Instant::now();
    let mut da = core.docs.remove(&a).unwrap();
    let mut db = core.docs.remove(&b).unwrap();
    let (items, st) = compare::compare(&mut da, &mut db, 2000)?;
    println!("compare in {:?}: {:?}", t.elapsed(), st);
    for it in items.iter().take(6) { println!("{} p{}→p{} {:?} => {:?}", it.kind, it.old_page + 1, it.new_page + 1, it.old_text.chars().take(60).collect::<String>(), it.new_text.chars().take(60).collect::<String>()); }
    std::fs::write("/tmp/cmp_old.png", render::render_png(&mut da, 2, 1.0, true)?)?;
    std::fs::write("/tmp/cmp_new.png", render::render_png(&mut db, 2, 1.0, true)?)?;
    Ok(())
}
