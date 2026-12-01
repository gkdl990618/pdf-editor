use pdfcore::*;
use pdfcore::annots::*;
use pdfcore::doc::*;
use pdfcore::fonts::TextStyle;
use std::path::Path;
fn m(kind: &str) -> AnnotModel { AnnotModel { kind: kind.into(), author: "유동현".into(), ..Default::default() } }
fn main() -> anyhow::Result<()> {
    let rot: i32 = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(0);
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let src = pages::load_external(Path::new("/mnt/user-data/uploads/aaa569f0-alpdf_409_manual.pdf"), None)?;
    let lo = pages::extract(&src, &[8, 9])?;
    let mut d = Doc::from_lopdf(core.pdfium, 1, lo, "t.pdf".into(), None)?;
    if rot != 0 { d.edit("rot", Changed::All, |lo, p| pages::rotate_pages(lo, p, &[0], rot))?; }
    let t = text::page_text(&mut d, 0)?;
    // find the title chars "알PDF 소개" line rects
    let hit = text::search(&mut d, "알PDF 소개", false, false, 0, 1)?;
    let rects = hit.get(0).map(|h| h.rects.clone()).unwrap_or(vec![[100.0,100.0,200.0,120.0]]);
    println!("hit rects {:?} chars {}", rects, t.len());
    let mut specs = vec![];
    let mut a = m("highlight"); a.rects = rects.clone(); a.color = "#FFEB3B".into(); a.opacity = 0.6; specs.push(a);
    let mut a = m("underline"); a.rects = rects.iter().map(|r| [r[0], r[1]+40.0, r[2], r[3]+40.0]).collect(); a.color = "#E53935".into(); specs.push(a);
    let mut a = m("squiggly"); a.rects = rects.iter().map(|r| [r[0], r[1]+70.0, r[2], r[3]+70.0]).collect(); a.color = "#1E88E5".into(); specs.push(a);
    let mut a = m("ink"); a.paths = vec![(0..40).map(|i| [60.0 + i as f32*5.0, 300.0 + (i as f32*0.4).sin()*20.0]).collect()]; a.color = "#8E24AA".into(); a.width = 3.0; specs.push(a);
    let mut a = m("square"); a.rect = [60.0, 350.0, 200.0, 420.0]; a.color = "#43A047".into(); a.width = 2.0; a.fill = Some("#C8E6C9".into()); a.opacity = 0.8; specs.push(a);
    let mut a = m("circle"); a.rect = [220.0, 350.0, 320.0, 420.0]; a.color = "#F4511E".into(); a.width = 2.0; a.dash = true; specs.push(a);
    let mut a = m("line"); a.points = vec![[340.0, 360.0], [500.0, 410.0]]; a.color = "#000000".into(); a.width = 2.0; a.end_arrow = "ClosedArrow".into(); a.start_arrow = "Circle".into(); specs.push(a);
    let mut a = m("freetext"); a.variant = "textbox".into(); a.rect = [60.0, 440.0, 260.0, 500.0]; a.text = "텍스트 박스: 자동 줄바꿈이 되는 긴 문장 테스트입니다. Hello!".into(); a.color = "#5E35B1".into(); a.width = 1.0; a.fill = Some("#F3E5F5".into()); a.style = Some(TextStyle { size: 11.0, ..Default::default() }); specs.push(a);
    let mut a = m("freetext"); a.variant = "callout".into(); a.rect = [330.0, 440.0, 520.0, 480.0]; a.points = vec![[300.0, 540.0], [330.0, 500.0]]; a.text = "말풍선 주석".into(); a.color = "#D81B60".into(); a.width = 1.0; a.style = Some(TextStyle { size: 14.0, bold: true, color: "#D81B60".into(), ..Default::default() }); specs.push(a);
    let mut a = m("freetext"); a.variant = "typewriter".into(); a.rect = [60.0, 520.0, 160.0, 540.0]; a.text = "타자기 Typewriter".into(); a.style = Some(TextStyle { size: 13.0, color: "#0D47A1".into(), ..Default::default() }); specs.push(a);
    let mut a = m("note"); a.points = vec![[540.0, 300.0]]; a.color = "#FFC107".into(); a.contents = "노트 메모".into(); specs.push(a);
    let mut a = m("stamp"); a.rect = [60.0, 580.0, 220.0, 640.0]; a.stamp = Some(StampModel { kind: "standard".into(), text: "승인됨".into(), color: "#C62828".into(), shape: "round".into(), ..Default::default() }); specs.push(a);
    let mut a = m("stamp"); a.rect = [240.0, 570.0, 420.0, 640.0]; a.stamp = Some(StampModel { kind: "dynamic".into(), text: "검토 완료".into(), sub: "유동현 · 2026-12-01 14:30".into(), color: "#1565C0".into(), shape: "round".into(), ..Default::default() }); specs.push(a);
    let mut a = m("stamp"); a.rect = [440.0, 560.0, 520.0, 640.0]; a.stamp = Some(StampModel { kind: "seal".into(), text: "유동\n현인".into(), color: "#D32F2F".into(), shape: "circle".into(), ..Default::default() }); specs.push(a);
    let mut a = m("distance"); a.points = vec![[60.0, 680.0], [260.0, 680.0]]; a.color = "#E65100".into(); a.width = 1.0; a.measure = Some(MeasureModel::default()); specs.push(a);
    let mut a = m("area_measure"); a.points = vec![[300.0, 670.0], [420.0, 670.0], [420.0, 760.0], [300.0, 760.0]]; a.color = "#00897B".into(); a.width = 1.0; a.measure = Some(MeasureModel { to_unit: "cm".into(), to_value: 0.1, ..Default::default() }); specs.push(a);
    let mut a = m("stamp"); a.rect = [440.0, 670.0, 560.0, 720.0]; a.stamp = Some(StampModel { kind: "drawn".into(), color: "#000080".into(), paths: vec![vec![[0.05,0.7],[0.2,0.2],[0.35,0.8],[0.5,0.3],[0.65,0.75],[0.95,0.4]]], ..Default::default() }); specs.push(a);
    let mut a = m("caret"); a.rect = [200.0, 300.0, 208.0, 312.0]; a.color = "#2E7D32".into(); a.contents = "삽입".into(); specs.push(a);
    let mut a = m("link"); a.rect = [60.0, 770.0, 200.0, 790.0]; a.uri = Some("https://www.pknu.ac.kr".into()); a.border = true; a.color = "#1E88E5".into(); specs.push(a);
    let n = specs.len();
    for s in &specs {
        let (pi, gv, gn) = (d.pages[0].clone(), d.geom(0), d.geom_noview(0));
        d.edit("annot", Changed::Pages(vec![0]), |lo, _| create(lo, &pi, &gv, &gn, s).map(|_| ()))?;
    }
    let list = annots::list(&d.lo, d.pages[0].id, &d.geom(0));
    println!("created {} listed {}", n, list.len());
    // move the square, resize the textbox, recolor the circle
    let sq = list.iter().find(|a| a.model.kind == "square").unwrap().id.clone();
    let tb = list.iter().find(|a| a.model.kind == "freetext" && a.model.variant == "textbox").unwrap().clone();
    let (pi, gv, gn) = (d.pages[0].clone(), d.geom(0), d.geom_noview(0));
    d.edit("move", Changed::Pages(vec![0]), |lo, _| update(lo, parse_id(&sq)?, &gv, &gn, &AnnotPatch { dx: 20.0, dy: -20.0, ..Default::default() }))?;
    let r = tb.model.rect;
    d.edit("resize", Changed::Pages(vec![0]), |lo, _| update(lo, parse_id(&tb.id)?, &gv, &gn, &AnnotPatch { rect: Some([r[0], r[1], r[2] + 40.0, r[3] + 10.0]), ..Default::default() }))?;
    let mut tm = tb.model.clone(); tm.text = "수정된 텍스트 박스 내용".into(); tm.color = "#00838F".into();
    d.edit("style", Changed::Pages(vec![0]), |lo, _| update(lo, parse_id(&tb.id)?, &gv, &gn, &AnnotPatch { model: Some(tm.clone()), ..Default::default() }))?;
    d.edit("erase", Changed::Pages(vec![0]), |lo, _| erase_ink(lo, pi.id, &gv, &gn, &[[150.0, 280.0], [150.0, 330.0]], 8.0).map(|_| ()))?;
    // edit objects
    let om = objects::ObjModel { kind: "text".into(), rect: [300.0, 200.0, 540.0, 260.0], text: "편집 > 텍스트 추가 (페이지 내용)".into(), style: TextStyle { size: 14.0, color: "#AD1457".into(), ..Default::default() }, ..Default::default() };
    d.edit("obj", Changed::Pages(vec![0]), |lo, _| objects::add(lo, &pi, &gv, &gn, &om).map(|_| ()))?;
    let objs = objects::list(&d.lo, pi.id, &d.geom(0));
    println!("objects: {:?}", objs.iter().map(|o| o.model.rect).collect::<Vec<_>>());
    // decorations
    let mut wm = deco::DecoParams { kind: "watermark".into(), text: "CONFIDENTIAL\n대외비".into(), rotation: 45.0, opacity: 0.25, text_scale: 70.0, ..Default::default() };
    wm.style.bold = true; wm.style.color = "#7E57C2".into();
    let pages = d.pages.clone();
    d.edit("wm", Changed::All, |lo, _| deco::apply(lo, &pages, &wm).map(|_| ()))?;
    let hf = deco::DecoParams { kind: "header".into(), hf: vec!["PDF editor".into(), "".into(), "<<date>>".into(), "".into(), "- <<page>> / <<pages>> -".into(), "".into()], style: TextStyle { size: 9.0, color: "#555555".into(), ..Default::default() }, opacity: 1.0, ..Default::default() };
    d.edit("hf", Changed::All, |lo, _| deco::apply(lo, &pages, &hf).map(|_| ()))?;
    let bt = deco::DecoParams { kind: "bates".into(), prefix: "BPE-".into(), position: "br".into(), margin: [36.0, 30.0, 36.0, 12.0], style: TextStyle { size: 8.0, color: "#C62828".into(), ..Default::default() }, opacity: 1.0, ..Default::default() };
    d.edit("bates", Changed::All, |lo, _| deco::apply(lo, &pages, &bt).map(|_| ()))?;
    let decos = deco::list(&d.lo, &d.pages);
    println!("decos: {:?}", decos.iter().map(|x| (&x.kind, x.pages.len())).collect::<Vec<_>>());
    std::fs::write(format!("/tmp/annot_r{rot}.png"), render::render_png(&d, 0, 1.4, true)?)?;
    d.save(Path::new(&format!("/tmp/annot_r{rot}.pdf")), None)?;
    // reopen saved file and list
    let d2 = core.open(Path::new(&format!("/tmp/annot_r{rot}.pdf")), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("reopened annots: {}  undo-able ok", annots::list(&d2.lo, d2.pages[0].id, &d2.geom(0)).len());
    Ok(())
}
