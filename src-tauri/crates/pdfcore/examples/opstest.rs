use pdfcore::*;
use pdfcore::doc::*;
use std::path::{Path, PathBuf};
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let manual = PathBuf::from("/mnt/user-data/uploads/aaa569f0-alpdf_409_manual.pdf");
    let d = core.open(&manual, None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let n = d.page_count();
    // page ops
    d.edit("rot", Changed::All, |lo, p| pages::rotate_pages(lo, p, &[0, 1], 90))?;
    d.edit("del", Changed::All, |lo, _| pages::delete_pages(lo, &[2, 3]))?;
    d.edit("move", Changed::All, |lo, _| pages::move_pages(lo, &[0], 5))?;
    d.edit("blank", Changed::All, |lo, _| pages::insert_blank(lo, 0, 595.0, 842.0, 2))?;
    println!("after ops pages {} (orig {n})", d.page_count());
    let g = d.geom(4);
    let r = pages::margins_to_user(&g, [30.0, 40.0, 30.0, 40.0]);
    d.edit("crop", Changed::All, |lo, p| pages::crop_pages(lo, p, &[4], &[r]))?;
    d.edit("resize", Changed::All, |lo, p| pages::resize_pages(lo, p, &[5], 842.0, 595.0, "fit"))?;
    d.edit("labels", Changed::All, |lo, _| write_label_ranges(lo, &[LabelRange { start: 0, style: "r".into(), prefix: "".into(), first: 1 }, LabelRange { start: 2, style: "D".into(), prefix: "P-".into(), first: 1 }]))?;
    println!("labels: {:?}", d.info().pages.iter().take(4).map(|p| p.label.clone()).collect::<Vec<_>>());
    d.edit("box", Changed::All, |lo, p| pages::set_box(lo, p, &[6], "trim", &[[20.0, 20.0, 500.0, 800.0]]))?;
    let view_rot = d.view_rot;
    d.edit("split regions", Changed::All, |lo, p| pages::split_page_regions(lo, p, &[7], &|pi: &PageInfo| { let g = geom::PageGeom { crop: pi.crop, rot: geom::norm_rot((pi.rot + view_rot) as i64) }; let (w, h) = g.display_size(); vec![g.rect_to_user([0.0, 0.0, w / 2.0, h]), g.rect_to_user([w / 2.0, 0.0, w, h])] }))?;
    println!("after split regions pages {}", d.page_count());
    let auto = outline::auto_outline(d)?;
    println!("auto outline top-level {} first={:?}", auto.len(), auto.first().map(|o| (&o.title, o.page)));
    d.edit("outline", Changed::None, |lo, p| outline::write_outline(lo, p, &auto))?;
    println!("outline read back {}", outline::read_outline(d).len());
    // undo / redo
    d.undo()?; d.redo()?;
    std::fs::write("/tmp/ops_p6.png", render::render_png(d, 5, 0.6, true)?)?;
    d.save(Path::new("/tmp/ops.pdf"), Some("1.7"))?;
    let lo = pages::extract(&d.lo, &[0, 4, 10])?; let mut lo = lo; println!("extract -> {} bytes", pages::save_document(&mut lo, Path::new("/tmp/ext.pdf"))?);
    // merge + split + compress
    let m = pages::merge(&[(manual.clone(), vec![0, 1, 2]), (PathBuf::from("/tmp/ext.pdf"), vec![]), (PathBuf::from("/home/claude/app-icon.png"), vec![])], true)?;
    let mut m = m; println!("merge -> {} bytes, pages {}", pages::save_document(&mut m, Path::new("/tmp/merged.pdf"))?, page_ids(&m)?.len());
    let groups = pages::split_groups_by_size(&pages::load_external(Path::new("/tmp/merged.pdf"), None)?, 60_000)?;
    println!("split by size groups: {:?}", groups.iter().map(|g| g.len()).collect::<Vec<_>>());
    for (lvl, o) in [("low", compress::CompressOpts { images: false, ..Default::default() }), ("medium", compress::CompressOpts::default()), ("high", compress::CompressOpts { max_dim: 1000, quality: 55, remove_metadata: true, ..Default::default() })] {
        let r = compress::compress_file(&manual, Path::new(&format!("/tmp/c_{lvl}.pdf")), &o)?;
        println!("compress {lvl}: {} -> {} ({} images)", r.before, r.after, r.images);
    }
    let d2 = core.open(Path::new("/tmp/c_high.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    std::fs::write("/tmp/c_high_p20.png", render::render_png(d2, 19, 0.8, true)?)?;
    let d3 = core.open(Path::new("/tmp/ops.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("reopen ops.pdf pages {} labels {:?}", d3.page_count(), d3.info().pages.iter().take(3).map(|p| p.label.clone()).collect::<Vec<_>>());
    Ok(())
}
