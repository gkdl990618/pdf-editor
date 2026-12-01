use pdfcore::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    let args: Vec<String> = std::env::args().collect();
    let d = core.open(Path::new(&args[1]), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let p: usize = args[2].parse::<usize>()? - 1;
    if args.len() == 4 { print!("{}", convert::debug_figs(d, p)?); return Ok(()); }
    if args.len() > 4 { print!("{}", convert::debug_rows(d, p, args[3].parse()?, args[4].parse()?)?); } else { print!("{}", convert::debug_page(d, p)?); }
    Ok(())
}
