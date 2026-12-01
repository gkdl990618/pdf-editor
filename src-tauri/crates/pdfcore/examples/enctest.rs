use pdfcore::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    for (f, pw) in [("/tmp/enc_owner.pdf", None), ("/tmp/enc_user.pdf", None), ("/tmp/enc_user.pdf", Some("wrong")), ("/tmp/enc_user.pdf", Some("1234"))] {
        match core.open(Path::new(f), pw) {
            Ok(d) => { let t = text::page_text(d, 0)?; println!("{f} {:?}: OK pages={} enc={} text='{}'", pw, d.page_count(), d.was_encrypted, t.text_range(0, 20).replace('\n', " ")); }
            Err(e) => println!("{f} {:?}: ERR {e}", pw),
        }
    }
    Ok(())
}
