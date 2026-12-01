use pdfcore::doc::*;
use pdfcore::forms::{self, FieldValue, NewField};
use pdfcore::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let d = core.open(Path::new("/tmp/cv/twocol.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let page = 3;
    let pi = d.pages[page].clone();
    let gv = d.geom(page);
    let (t, c) = d.edit("필드", Changed::Pages(vec![page]), |lo, _| {
        let t = forms::add_field(lo, &pi, &gv, &NewField { kind: "text".into(), rect: [60.0, 60.0, 260.0, 82.0], name: "이름".into(), multiline: false, font_size: 0.0 })?;
        let c = forms::add_field(lo, &pi, &gv, &NewField { kind: "checkbox".into(), rect: [280.0, 62.0, 298.0, 80.0], name: String::new(), multiline: false, font_size: 0.0 })?;
        Ok((t, c))
    })?;
    let gn = d.geom_noview(page);
    d.edit("입력", Changed::Pages(vec![page]), |lo, _| {
        forms::set_value(lo, &t, &FieldValue { text: "유동현 Yoo 123".into(), checked: false }, &gn)?;
        forms::set_value(lo, &c, &FieldValue { text: String::new(), checked: true }, &gn)?;
        Ok(())
    })?;
    for f in forms::page_fields(&d.lo, d.pages[page].id, &d.geom(page)) {
        println!("{:?}", f);
    }
    std::fs::write("/tmp/cv/form_render.png", render::render_png(d, page, 1.5, true)?)?;
    d.save(Path::new("/tmp/cv/form_saved.pdf"), None)?;
    Ok(())
}
