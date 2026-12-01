use pdfcore::*;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let lo = pages::load_external(Path::new("/tmp/manual.pdf"), None)?;
    let s = security::Security { user_password: "1234".into(), owner_password: "owner".into(), allow_print: true, allow_copy: false, ..Default::default() };
    let b = security::encrypted_bytes(&lo, &s)?;
    std::fs::write("/tmp/sec_user.pdf", &b)?;
    let s2 = security::Security { user_password: "".into(), owner_password: "own".into(), allow_print: false, allow_copy: false, ..Default::default() };
    std::fs::write("/tmp/sec_owner.pdf", security::encrypted_bytes(&lo, &s2)?)?;
    // reopen with our own loader
    let r = pages::load_external(Path::new("/tmp/sec_user.pdf"), Some("1234"))?;
    println!("reopened pages {}", r.get_pages().len());
    let bad = pages::load_external(Path::new("/tmp/sec_user.pdf"), Some("nope"));
    println!("wrong password -> {}", bad.is_err());
    let mut core = Core::new(Path::new("/home/claude/pdf-editor/src-tauri/pdfium"))?;
    match core.open(Path::new("/tmp/sec_user.pdf"), None) { Err(e) => println!("pdfium open without pw: {e}"), Ok(_) => println!("opened without pw?!") }
    let d = core.open(Path::new("/tmp/sec_user.pdf"), Some("1234")).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("pdfium open with pw pages {}", d.page_count());
    let d2 = core.open(Path::new("/tmp/sec_owner.pdf"), None).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("owner-only opens directly pages {}", d2.page_count());
    Ok(())
}
