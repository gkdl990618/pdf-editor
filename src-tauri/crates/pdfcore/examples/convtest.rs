use pdfcore::convert::{self, ConvertOpts};
use pdfcore::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let args: Vec<String> = std::env::args().collect();
    let src = &args[1];
    let out = &args[2];
    let pages: Vec<usize> = if args.len() > 3 { args[3].split(',').map(|s| s.parse::<usize>().unwrap() - 1).collect() } else { Vec::new() };
    let d = core.open(Path::new(src), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let pages = if pages.is_empty() { (0..d.page_count()).collect() } else { pages };
    let opts = ConvertOpts { pages, images: true, page_breaks: true, skip_headers: true };
    for fmt in ["docx", "hwpx", "xlsx", "pptx"] {
        let t = std::time::Instant::now();
        let mut prog = |_a: usize, _b: usize| {};
        let bytes = match fmt {
            "docx" => convert::to_docx(d, &opts, &mut prog)?,
            "hwpx" => convert::to_hwpx(d, &opts, &mut prog)?,
            "xlsx" => convert::to_xlsx(d, &opts, &mut prog)?,
            _ => convert::to_pptx(d, &opts, &mut prog)?,
        };
        std::fs::write(format!("{out}.{fmt}"), &bytes)?;
        println!("{fmt}: {} bytes in {:?}", bytes.len(), t.elapsed());
    }
    Ok(())
}
